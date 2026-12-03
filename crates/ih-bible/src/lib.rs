use ih_model::{Bible, Lenient};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

#[derive(Debug, thiserror::Error)]
pub enum ReferenceError {
    #[error("no se encontró el libro {0}")]
    Book(String),
    #[error("el nombre de libro {0} coincide con más de un libro")]
    AmbiguousBook(String),
    #[error("no se encontró el capítulo {0}")]
    Chapter(u64),
    #[error("no se encontró el versículo {0}")]
    Verse(u64),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Match<'a> {
    pub book: &'a str,
    pub chapter: u64,
    pub verse: u64,
    pub text: &'a str,
}

/// Resuelve un nombre, nombre alternativo o abreviatura y devuelve el versículo.
pub fn verse<'a>(
    bible: &'a Bible,
    book: &str,
    chapter: u64,
    verse: u64,
) -> Result<&'a str, ReferenceError> {
    let key = normalized(book.trim());
    let mut books = bible
        .books
        .typed()
        .into_iter()
        .flatten()
        .filter_map(Lenient::as_valid)
        .filter(|book| {
            !key.is_empty()
                && [&book.name, &book.custom_name, &book.abbreviation]
                    .iter()
                    .filter_map(|name| name.typed())
                    .any(|name| normalized(name.trim()) == key)
        });
    let record = books
        .next()
        .ok_or_else(|| ReferenceError::Book(book.to_owned()))?;
    if books.next().is_some() {
        return Err(ReferenceError::AmbiguousBook(book.to_owned()));
    }
    let chapter_record = record
        .chapters
        .typed()
        .into_iter()
        .flatten()
        .filter_map(Lenient::as_valid)
        .find(|record| record.reference_number() == Some(chapter))
        .ok_or(ReferenceError::Chapter(chapter))?;
    chapter_record
        .verses
        .typed()
        .into_iter()
        .flatten()
        .filter_map(Lenient::as_valid)
        .find(|record| record.reference_number() == Some(verse))
        .and_then(verse_text)
        .ok_or(ReferenceError::Verse(verse))
}

/// Búsqueda literal sin distinción de mayúsculas ni tildes.
pub fn search<'a>(bible: &'a Bible, query: &str) -> Vec<Match<'a>> {
    let query = normalized(query.trim());
    if query.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for book in bible
        .books
        .typed()
        .into_iter()
        .flatten()
        .filter_map(Lenient::as_valid)
    {
        let Some(name) = book
            .custom_name
            .typed()
            .filter(|name| !name.is_empty())
            .or_else(|| book.name.typed())
            .or_else(|| book.abbreviation.typed())
        else {
            continue;
        };
        for chapter in book
            .chapters
            .typed()
            .into_iter()
            .flatten()
            .filter_map(Lenient::as_valid)
        {
            let Some(number) = chapter.reference_number() else {
                continue;
            };
            for verse in chapter
                .verses
                .typed()
                .into_iter()
                .flatten()
                .filter_map(Lenient::as_valid)
            {
                if let (Some(verse), Some(text)) = (verse.reference_number(), verse_text(verse))
                    && normalized(text).contains(&query)
                {
                    found.push(Match {
                        book: name,
                        chapter: number,
                        verse,
                        text,
                    });
                }
            }
        }
    }
    found
}

fn verse_text(verse: &ih_model::Verse) -> Option<&str> {
    verse
        .text
        .typed()
        .or_else(|| verse.value.typed())
        .map(String::as_str)
}

fn normalized(text: &str) -> String {
    text.nfd()
        .filter(|&letter| !is_combining_mark(letter))
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn resolves_numbers_as_strings_and_integers_from_fsb() {
        let file = ih_model::parse_bible(include_bytes!(
            "../../../qa-fixtures/freeshow-real/FreeShow/Bibles/RV1909 muestra.fsb"
        ))
        .unwrap()
        .value;
        let bible = file.bible().as_valid().unwrap();
        assert_eq!(
            super::verse(bible, "Genesis", 1, 3).unwrap(),
            "Y dijo Dios: Sea la luz: y fué la luz."
        );
        assert!(
            super::search(bible, "sea la luz")
                .iter()
                .any(|verse| verse.chapter == 1 && verse.verse == 3)
        );
    }
}
