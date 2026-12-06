//! Lectura de Biblias locales de FreeShow. No abre archivos para escritura.

mod folder;
mod reference;

pub use folder::{BibleEntry, BibleLibrary, open_file};
pub use reference::{
    ReferenceError, VerseId, build_full_reference_range, get_reference_text, join_range,
};

use ih_model::{BibleFile, IndexMap, Lenient, Open, ParseError, Presence, parse_bible};
use reference::parse_selection;
use std::{io, path::PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum BibleError {
    #[error("no se pudo leer {path:?}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("la Biblia {0:?} excede el tamaño admitido")]
    TooLarge(PathBuf),
    #[error("no se encontró la Biblia {0:?}")]
    NotFound(String),
    #[error("nombre de archivo de Biblia inválido: {0:?}")]
    InvalidName(String),
    #[error(transparent)]
    Json(#[from] ParseError),
    #[error("el .fsb necesita la tupla [id, Bible]")]
    Envelope,
    #[error("campo de Biblia inválido o ausente: {0}")]
    InvalidField(&'static str),
}

#[derive(Debug, thiserror::Error)]
pub enum LookupError {
    #[error(transparent)]
    Reference(#[from] ReferenceError),
    #[error("libro no encontrado: {0}")]
    Book(String),
    #[error("capítulo no encontrado: {0}")]
    Chapter(u64),
    #[error("versículos no encontrados en el capítulo {0}")]
    Verses(u64),
}

/// Vista de lectura de una tupla `[id, Bible]`.
#[derive(Debug)]
pub struct Scripture {
    pub id: String,
    pub name: String,
    pub metadata: IndexMap<String, String>,
    pub copyright: Option<String>,
    books: Vec<Book>,
}

#[derive(Debug)]
pub struct Book {
    pub number: u64,
    pub name: String,
    pub custom_name: Option<String>,
    pub abbreviation: Option<String>,
    chapters: Vec<Chapter>,
}

#[derive(Debug)]
pub struct Chapter {
    pub number: u64,
    verses: Vec<Verse>,
}

#[derive(Debug)]
pub struct Verse {
    pub number: VerseId,
    pub text: String,
}

#[derive(Debug)]
pub struct Passage<'a> {
    pub book: &'a Book,
    pub chapter: &'a Chapter,
    pub verses: Vec<&'a Verse>,
}

impl Scripture {
    /// Lee el formato de disco de loadScripture (responsesMain.ts:311).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, BibleError> {
        Self::read(bytes, None, None)
    }

    pub(crate) fn read(
        bytes: &[u8],
        expected_id: Option<&str>,
        file_stem: Option<&str>,
    ) -> Result<Self, BibleError> {
        let BibleFile::Envelope { id, bible, .. } = parse_bible(bytes)?.value else {
            return Err(BibleError::Envelope);
        };
        let bible = valid(bible).ok_or(BibleError::Envelope)?;
        // loadFile (files.ts:456) reemplaza la identidad en memoria.
        let id = match expected_id.filter(|id| !id.is_empty()) {
            Some(id) => id.to_owned(),
            None => valid(id).ok_or(BibleError::Envelope)?,
        };
        let books = required(bible.books, "books")?;
        // loadScripture (responsesMain.ts:322) decide una vez para toda la Biblia.
        let migrate_value = books
            .first()
            .and_then(Lenient::as_valid)
            .and_then(|book| book.chapters.typed()?.first()?.as_valid())
            .and_then(|chapter| chapter.verses.typed()?.first()?.as_valid())
            .and_then(|verse| verse.value.typed())
            .is_some_and(|value| !value.is_empty());
        let books = books
            .into_iter()
            .map(|book| Book::from_model(book, migrate_value))
            .collect::<Result<_, _>>()?;
        let metadata = optional(bible.metadata, "metadata")?
            .unwrap_or_default()
            .into_iter()
            .map(|(key, value)| {
                let value = valid(value).ok_or(BibleError::InvalidField("metadata.*"))?;
                Ok((key, value))
            })
            .collect::<Result<_, BibleError>>()?;
        Ok(Self {
            id,
            name: optional(bible.name, "name")?
                .or_else(|| file_stem.map(str::to_owned))
                .ok_or(BibleError::InvalidField("name"))?,
            metadata,
            copyright: optional(bible.copyright, "copyright")?,
            books,
        })
    }

    pub fn books(&self) -> &[Book] {
        &self.books
    }

    pub fn book(&self, number: u64) -> Option<&Book> {
        self.books.iter().find(|book| book.number == number)
    }

    /// Obtiene un rango en un libro y capítulo dados por número. La selección
    /// acepta `2`, `2-5+8` y subversículos como `2_1`.
    pub fn range(&self, book: u64, chapter: u64, verses: &str) -> Result<Passage<'_>, LookupError> {
        let book = self
            .book(book)
            .ok_or_else(|| LookupError::Book(book.to_string()))?;
        let (_, verses) = parse_selection(&format!("{chapter}:{verses}"))?;
        book.passage(chapter, &verses)
    }

    /// Busca, por ejemplo, `1 Juan 2:1-5+8 ; 3:2` o `Salmos 23`.
    /// Acepta el nombre del libro, el nombre personalizado o la abreviatura.
    pub fn search(&self, reference: &str) -> Result<Vec<Passage<'_>>, LookupError> {
        let reference = reference.trim();
        for (index, character) in reference.char_indices().rev() {
            if !character.is_whitespace() {
                continue;
            }
            let label = reference[..index].trim_end().to_lowercase();
            let Some(book) = self.books.iter().find(|book| book.matches(&label)) else {
                continue;
            };
            return reference[index..]
                .trim()
                .split(';')
                .map(|part| {
                    let (chapter, verses) = parse_selection(part.trim())?;
                    book.passage(chapter, &verses)
                })
                .collect();
        }
        Err(LookupError::Book(reference.to_owned()))
    }
}

impl Book {
    fn from_model(book: Lenient<ih_model::Book>, migrate_value: bool) -> Result<Self, BibleError> {
        let book = valid(book).ok_or(BibleError::InvalidField("books[]"))?;
        Ok(Self {
            number: read_number(book.number, "books[].number")?,
            name: required(book.name, "books[].name")?,
            custom_name: optional(book.custom_name, "books[].customName")?,
            abbreviation: optional(book.abbreviation, "books[].abbreviation")?,
            chapters: required(book.chapters, "books[].chapters")?
                .into_iter()
                .map(|chapter| Chapter::from_model(chapter, migrate_value))
                .collect::<Result<_, _>>()?,
        })
    }

    pub fn chapters(&self) -> &[Chapter] {
        &self.chapters
    }

    pub fn chapter(&self, number: u64) -> Option<&Chapter> {
        self.chapters
            .iter()
            .find(|chapter| chapter.number == number)
    }

    fn matches(&self, lowercase_label: &str) -> bool {
        [
            Some(self.name.as_str()),
            self.custom_name.as_deref(),
            self.abbreviation.as_deref(),
        ]
        .into_iter()
        .flatten()
        .any(|name| !name.is_empty() && name.to_lowercase() == lowercase_label)
    }

    fn passage(&self, chapter: u64, ranges: &[VerseId]) -> Result<Passage<'_>, LookupError> {
        let chapter = self.chapter(chapter).ok_or(LookupError::Chapter(chapter))?;
        let verses: Vec<_> = chapter
            .verses()
            .iter()
            .filter(|verse| {
                ranges.is_empty() || ranges.iter().any(|range| range.selects(verse.number))
            })
            .collect();
        if verses.is_empty() && !ranges.is_empty() {
            return Err(LookupError::Verses(chapter.number));
        }
        Ok(Passage {
            book: self,
            chapter,
            verses,
        })
    }
}

impl Chapter {
    fn from_model(
        chapter: Lenient<ih_model::Chapter>,
        migrate_value: bool,
    ) -> Result<Self, BibleError> {
        let chapter = valid(chapter).ok_or(BibleError::InvalidField("books[].chapters[]"))?;
        Ok(Self {
            number: read_number(chapter.number, "books[].chapters[].number")?,
            verses: required(chapter.verses, "books[].chapters[].verses")?
                .into_iter()
                .map(|verse| Verse::from_model(verse, migrate_value))
                .collect::<Result<_, _>>()?,
        })
    }

    pub fn verses(&self) -> &[Verse] {
        &self.verses
    }
}

impl Verse {
    fn from_model(
        verse: Lenient<ih_model::Verse>,
        migrate_value: bool,
    ) -> Result<Self, BibleError> {
        let verse = valid(verse).ok_or(BibleError::InvalidField("books[].chapters[].verses[]"))?;
        const NUMBER: &str = "books[].chapters[].verses[].number";
        const TEXT: &str = "books[].chapters[].verses[].text";
        let number = match &verse.number {
            Presence::Value(Lenient::Valid(number) | Lenient::Duplicate { value: number, .. }) => {
                number.to_string().parse()
            }
            Presence::Value(Lenient::Raw { raw, .. }) => {
                let token = raw.get();
                if token.starts_with('"') {
                    serde_json::from_str::<String>(token)
                        .map_err(|_| BibleError::InvalidField(NUMBER))?
                        .parse()
                } else {
                    token.parse()
                }
            }
            _ => return Err(BibleError::InvalidField(NUMBER)),
        }
        .map_err(|_| BibleError::InvalidField(NUMBER))?;
        // responsesMain.ts:325-328. Un texto vacío necesita el valor legado
        // solo cuando ese formato se detectó en el primer versículo.
        let mut text = optional(verse.text, TEXT)?.unwrap_or_default();
        if migrate_value && text.is_empty() {
            text = optional(verse.value, "books[].chapters[].verses[].value")?.unwrap_or_default();
        }
        Ok(Self { number, text })
    }
}

fn read_number(field: Open<u64>, name: &'static str) -> Result<u64, BibleError> {
    if let Some(number) = field.typed() {
        return Ok(*number);
    }
    // Los FS exportados por FreeShow también usan números como cadenas.
    field
        .raw_json()
        .and_then(|raw| serde_json::from_str::<String>(raw).ok())
        .and_then(|number| number.parse().ok())
        .ok_or(BibleError::InvalidField(name))
}

fn valid<T>(field: Lenient<T>) -> Option<T> {
    match field {
        Lenient::Valid(value) | Lenient::Duplicate { value, .. } => Some(value),
        Lenient::Raw { .. } => None,
    }
}

fn required<T>(field: Open<T>, name: &'static str) -> Result<T, BibleError> {
    optional(field, name)?.ok_or(BibleError::InvalidField(name))
}

fn optional<T>(field: Open<T>, name: &'static str) -> Result<Option<T>, BibleError> {
    match field {
        Presence::Absent | Presence::Null => Ok(None),
        Presence::Value(value) => valid(value).map(Some).ok_or(BibleError::InvalidField(name)),
    }
}
