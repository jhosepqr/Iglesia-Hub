use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    path::Path,
};

use flate2::read::GzDecoder;
use ih_model::{Bible, BibleFile, Book, Chapter, Lenient, Open, Presence, Verse};
use rusqlite::{Connection, OpenFlags};

use crate::LoadedBible;

const MAX_BYTES: u64 = 128 * 1024 * 1024;
const MAX_VERSES: i64 = 100_000;

#[derive(Debug, thiserror::Error)]
pub enum MyBibleError {
    #[error("No se pudo leer el archivo bíblico: {0}")]
    Io(#[from] io::Error),
    #[error("El archivo no tiene el formato SQLite de MyBible: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("El archivo supera el tamaño permitido para una Biblia SQLite.")]
    TooLarge,
    #[error("El archivo no contiene libros y versículos válidos de MyBible.")]
    InvalidContents,
}

/// Open a MyBible archive selected by the operator without writing to it.
pub fn read_mybible(path: &Path, compressed: bool) -> Result<LoadedBible, MyBibleError> {
    if fs::metadata(path)?.len() > MAX_BYTES {
        return Err(MyBibleError::TooLarge);
    }
    let Some(label) = path.file_name() else {
        return Err(MyBibleError::InvalidContents);
    };
    let label = label.to_string_lossy();
    if compressed {
        let temporary = tempfile::tempdir()?;
        let database = temporary.path().join("biblia.sqlite");
        let mut expanded = GzDecoder::new(File::open(path)?).take(MAX_BYTES + 1);
        let written = io::copy(&mut expanded, &mut File::create(&database)?)?;
        if written > MAX_BYTES {
            return Err(MyBibleError::TooLarge);
        }
        load_database(&database, &label)
    } else {
        load_database(path, &label)
    }
}

struct BookRows {
    title: String,
    abbreviation: String,
    chapters: BTreeMap<u64, Vec<Lenient<Verse>>>,
}

fn load_database(path: &Path, label: &str) -> Result<LoadedBible, MyBibleError> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.pragma_update(None, "trusted_schema", false)?;
    let mut rows = BTreeMap::new();
    let mut books = db.prepare("SELECT book_number, long_name, short_name FROM books LIMIT 201")?;
    for record in books.query_map([], |row| {
        Ok((
            row.get::<_, u32>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })? {
        let (number, title, abbreviation) = record?;
        let entry = BookRows {
            title,
            abbreviation,
            chapters: BTreeMap::new(),
        };
        if rows.insert(number, entry).is_some() || rows.len() > 200 {
            return Err(MyBibleError::InvalidContents);
        }
    }
    let mut verses = db.prepare(
        "SELECT book_number, chapter, verse, text FROM verses          ORDER BY book_number, chapter, verse LIMIT ?1",
    )?;
    let mut count = 0;
    for record in verses.query_map([MAX_VERSES + 1], |row| {
        Ok((
            row.get::<_, u32>(0)?,
            row.get::<_, u32>(1)?,
            row.get::<_, u32>(2)?,
            row.get::<_, String>(3)?,
        ))
    })? {
        let (book, chapter, verse, text) = record?;
        count += 1;
        let Some(book) = rows.get_mut(&book) else {
            return Err(MyBibleError::InvalidContents);
        };
        if count > MAX_VERSES || chapter == 0 || verse == 0 {
            return Err(MyBibleError::InvalidContents);
        }
        let text = plain_text(&text);
        book.chapters
            .entry(u64::from(chapter))
            .or_default()
            .push(Lenient::Valid(Verse {
                number: open(u64::from(verse)),
                text: open(text),
                ..Verse::default()
            }));
    }
    if count == 0 {
        return Err(MyBibleError::InvalidContents);
    }
    let books = rows
        .into_iter()
        .filter(|(_, book)| !book.chapters.is_empty())
        .map(|(number, book)| {
            let custom_name = book
                .title
                .split_once(" (")
                .map(|(short, _)| open(short.to_owned()))
                .unwrap_or_default();
            let chapters = book
                .chapters
                .into_iter()
                .map(|(number, verses)| {
                    Lenient::Valid(Chapter {
                        number: open(number),
                        verses: open(verses),
                        ..Chapter::default()
                    })
                })
                .collect();
            Lenient::Valid(Book {
                number: open(u64::from(number)),
                name: open(book.title),
                custom_name,
                abbreviation: open(book.abbreviation),
                chapters: open(chapters),
                ..Book::default()
            })
        })
        .collect();
    let name = label
        .trim_end_matches(".gz")
        .rsplit_once('.')
        .map_or(label, |(name, _)| name);
    let bible = Bible {
        name: open(name.to_owned()),
        books: open(books),
        ..Bible::default()
    };
    Ok(LoadedBible {
        file: BibleFile::Bare(Lenient::Valid(bible)),
        diagnostics: Vec::new(),
    })
}

fn open<T>(value: T) -> Open<T> {
    Presence::Value(Lenient::Valid(value))
}

fn plain_text(mut source: &str) -> String {
    let mut result = String::with_capacity(source.len());
    let mut strong = false;
    while let Some((text, next)) = source.split_once('<') {
        if !strong {
            result.push_str(text);
        }
        let Some((tag, remainder)) = next.split_once('>') else {
            if !strong {
                result.push('<');
                result.push_str(next);
            }
            return result.trim().to_owned();
        };
        match tag {
            "S" => strong = true,
            "/S" => strong = false,
            _ => {}
        }
        source = remainder;
    }
    if !strong {
        result.push_str(source);
    }
    result.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn opens_a_compressed_mybible_archive_without_touching_it() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("sample.SQLite3");
        let db = Connection::open(&file).unwrap();
        db.execute_batch(
            "CREATE TABLE books(book_number, long_name, short_name);
         CREATE TABLE verses(book_number, chapter, verse, text);
         INSERT INTO books VALUES(10, 'Génesis', 'Gn');
         INSERT INTO verses VALUES(10, 1, 3, 'Sea la <i>luz</i>.<S>216</S>');",
        )
        .unwrap();
        db.close().unwrap();
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gzip.write_all(&fs::read(&file).unwrap()).unwrap();
        let bytes = gzip.finish().unwrap();
        let compressed = directory.path().join("sample.SQLite3.gz");
        fs::write(&compressed, &bytes).unwrap();
        let loaded = read_mybible(&compressed, true).unwrap();
        let bible = loaded.file.bible().as_valid().unwrap();
        let book = bible.books.typed().unwrap()[0].as_valid().unwrap();
        let chapter = book.chapters.typed().unwrap()[0].as_valid().unwrap();
        let verse = chapter.verses.typed().unwrap()[0].as_valid().unwrap();
        assert_eq!(verse.text.typed().unwrap(), "Sea la luz.");
        assert_eq!(fs::read(compressed).unwrap(), bytes);
    }
}
