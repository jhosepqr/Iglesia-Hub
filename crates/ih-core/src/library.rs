//! Catálogo y aperturas por ID. El contrato público no expone el índice de disco.

use crate::EngineError;
use camino::Utf8PathBuf;
use ih_model::{Diagnostic, DiagnosticKind};
use ih_store::{DataRoot, FileFailure, StoreError};
use std::io::ErrorKind;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ShowId(pub(crate) ih_store::ShowId);

impl ShowId {
    pub fn new(id: impl AsRef<str>) -> Option<Self> {
        ih_store::ShowId::new(id).map(Self)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BibleId(String);

impl BibleId {
    pub fn new(id: impl Into<String>) -> Option<Self> {
        let id = id.into();
        (!id.is_empty()).then_some(Self(id))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    pub generation: u64,
    pub shows: Vec<ShowEntry>,
    pub bibles: Vec<BibleEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowEntry {
    pub id: Option<String>,
    pub name: String,
    pub path: Utf8PathBuf,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BibleEntry {
    pub id: Option<String>,
    pub name: String,
    pub path: Utf8PathBuf,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub code: WarningCode,
    pub path: Utf8PathBuf,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarningCode {
    Corrupt,
    MissingId,
    Unreadable,
    DuplicateId,
    CaseMismatch,
    LeadingBom,
}

impl Catalog {
    pub(crate) fn from_root(generation: u64, root: &DataRoot) -> Self {
        let shows = root
            .list_shows()
            .iter()
            .map(|record| ShowEntry {
                id: record.id.as_ref().map(|id| id.as_str().to_owned()),
                name: record
                    .name
                    .clone()
                    .unwrap_or_else(|| record.file_name.clone()),
                path: record.path.clone(),
                warnings: warnings(
                    &record.path,
                    record.id.is_none(),
                    record.error.as_ref(),
                    &record.same_id,
                    &record.diagnostics,
                ),
            })
            .collect();
        let bibles = root
            .list_bibles()
            .iter()
            .map(|record| BibleEntry {
                id: record.id.clone(),
                name: record
                    .name
                    .clone()
                    .unwrap_or_else(|| record.file_name.clone()),
                path: record.path.clone(),
                warnings: warnings(
                    &record.path,
                    record.id.is_none(),
                    record.error.as_ref(),
                    &record.same_id,
                    &record.diagnostics,
                ),
            })
            .collect();
        Self {
            generation,
            shows,
            bibles,
        }
    }
}

fn warnings(
    path: &camino::Utf8Path,
    missing_id: bool,
    failure: Option<&FileFailure>,
    same_id: &[Utf8PathBuf],
    diagnostics: &[Diagnostic],
) -> Vec<Warning> {
    let warning = |code, detail| Warning {
        code,
        path: path.to_owned(),
        detail,
    };
    let mut result = Vec::new();
    if let Some(failure) = failure {
        let code = match failure {
            FileFailure::Parse(_) => WarningCode::Corrupt,
            FileFailure::Io(_) | FileFailure::TooLarge { .. } => WarningCode::Unreadable,
        };
        result.push(warning(code, failure.to_string()));
    } else if missing_id {
        result.push(warning(
            WarningCode::MissingId,
            "el archivo no tiene ID".into(),
        ));
    }
    if !same_id.is_empty() {
        let detail = same_id
            .iter()
            .map(|path| path.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        result.push(warning(WarningCode::DuplicateId, detail));
    }
    result.extend(diagnostics.iter().filter_map(|diagnostic| {
        let code = match diagnostic.kind {
            DiagnosticKind::ShowCase | DiagnosticKind::ScriptureCase => WarningCode::CaseMismatch,
            DiagnosticKind::LeadingBom => WarningCode::LeadingBom,
            _ => return None,
        };
        Some(warning(code, diagnostic.message.clone()))
    }));
    result
}

#[derive(Debug)]
pub struct OpenedBible {
    pub id: BibleId,
    pub name: String,
    pub copyright: Option<String>,
    pub books: Vec<BibleBook>,
}

#[derive(Debug)]
pub struct BibleBook {
    pub number: u64,
    pub name: String,
    pub chapters: Vec<BibleChapter>,
}

#[derive(Debug)]
pub struct BibleChapter {
    pub number: u64,
    pub verses: Vec<BibleVerse>,
}

#[derive(Debug)]
pub struct BibleVerse {
    pub number: f64,
    pub subverse: Option<u64>,
    pub end_number: Option<f64>,
    pub text: String,
}

pub(crate) fn open_bible(
    root: &DataRoot,
    id: BibleId,
    generation: u64,
) -> Result<OpenedBible, EngineError> {
    let record = root
        .read_bible(id.as_str())
        .map_err(|error| load_error(&error, id.as_str(), generation))?;
    // Se abre el archivo indexado sin reemplazar el ID de su tupla.
    let bible =
        ih_bible::open_file(record.path.as_std_path(), None).map_err(|error| match &error {
            ih_bible::BibleError::Io { source, .. } if source.kind() == ErrorKind::NotFound => {
                EngineError::stale(id.as_str(), generation)
            }
            _ => EngineError::read_error(&error),
        })?;
    if bible.id != id.as_str() {
        return Err(EngineError::stale(id.as_str(), generation));
    }
    let books = bible
        .books()
        .iter()
        .map(|book| BibleBook {
            number: book.number,
            name: book.name.clone(),
            chapters: book
                .chapters()
                .iter()
                .map(|chapter| BibleChapter {
                    number: chapter.number,
                    verses: chapter
                        .verses()
                        .iter()
                        .map(|verse| BibleVerse {
                            number: verse.number.id(),
                            subverse: verse.number.subverse(),
                            end_number: verse.number.end_number(),
                            text: verse.text.clone(),
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    Ok(OpenedBible {
        id,
        name: bible.name,
        copyright: bible.copyright,
        books,
    })
}

pub(crate) fn load_error(error: &StoreError, id: &str, generation: u64) -> EngineError {
    match error {
        StoreError::ShowNotFound { .. } | StoreError::BibleNotFound { .. } => {
            EngineError::NotFound { id: id.to_owned() }
        }
        StoreError::Stale { .. } | StoreError::NotFound { .. } => {
            EngineError::stale(id, generation)
        }
        StoreError::ShowLoad {
            failure: FileFailure::Io(source),
            ..
        }
        | StoreError::BibleLoad {
            failure: FileFailure::Io(source),
            ..
        } if source.kind == ErrorKind::NotFound => EngineError::stale(id, generation),
        StoreError::ShowLoad { failure, .. } | StoreError::BibleLoad { failure, .. } => {
            EngineError::read_error(failure)
        }
        _ => EngineError::read_error(error),
    }
}
