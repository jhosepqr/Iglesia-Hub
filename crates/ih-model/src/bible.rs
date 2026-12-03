//! Biblia (`.fsb`), alineada con `src/types/Bible.ts` y con lo que escribe
//! `saveScripture` en `src/electron/data/save.ts`.
//!
//! El archivo normal es `JSON.stringify([id, bible])`. `importFSB` también
//! acepta un objeto suelto (`bible[1] || bible`). Un `.show` objeto suelto
//! no entra por este parser: lo rechaza `parse_show`.
//!
//! `verse.value` es el texto de antes de 1.3.0. Sigue en el struct. Lo que
//! este modelo no nombra vuelve en `extra`.
//!
//! Los escalares son [`crate::Open`]. Un libro con la clave repetida sigue
//! tipado: gana el último valor y el parse lo anota en [`crate::Parsed`].

use crate::diag::{Diagnostic, DiagnosticKind};
use crate::json_value::JsonValue;
use crate::lenient::collect_fields;
use crate::lenient::{Lenient, Open, OpenList, OpenMap};
use crate::parse::{read_bytes, write_bytes};
use crate::presence::Presence;
use crate::{ParseError, Parsed};
use indexmap::IndexMap;
use serde::de::{self, Deserializer};
use serde::ser::{SerializeSeq, Serializer};
use serde::{Deserialize, Serialize};

/// Sobre de un `.fsb`.
#[derive(Debug, Clone, PartialEq)]
pub enum BibleFile {
    /// Objeto suelto. `importFSB` lo acepta.
    Bare(Lenient<Bible>),
    /// Tupla `[id, bible, ...]`. Los elementos de más se conservan.
    Envelope {
        id: Lenient<String>,
        bible: Lenient<Bible>,
        extra_elements: Vec<JsonValue>,
    },
}

impl BibleFile {
    /// Cuerpo de la biblia, sea objeto suelto o segundo elemento de la tupla.
    #[must_use]
    pub fn bible(&self) -> &Lenient<Bible> {
        match self {
            Self::Bare(bible) | Self::Envelope { bible, .. } => bible,
        }
    }

    /// Id de la tupla. Un objeto suelto no trae id de archivo.
    #[must_use]
    pub fn id(&self) -> Option<&Lenient<String>> {
        match self {
            Self::Bare(_) => None,
            Self::Envelope { id, .. } => Some(id),
        }
    }
}

/// Biblia local. Los campos de `json-bible` que no están acá quedan en `extra`.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Bible {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub metadata: OpenMap<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub copyright: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub books: OpenList<Book>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Libro. `customName` corrige nombres de XML que no cierran.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub number: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub custom_name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub abbreviation: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub chapters: OpenList<Chapter>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Capítulo.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub number: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub verses: OpenList<Verse>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Versículo. `value` es el campo pre 1.3.0; `text` es el actual.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Verse {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub number: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub value: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub text: Open<String>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

impl Chapter {
    #[must_use]
    pub fn reference_number(&self) -> Option<u64> {
        reference_number(&self.number)
    }
}

impl Verse {
    #[must_use]
    pub fn reference_number(&self) -> Option<u64> {
        reference_number(&self.number)
    }
}

fn reference_number(field: &Open<u64>) -> Option<u64> {
    // FreeShow's XML importers can write chapter and verse numbers as strings.
    // Resolve them for lookup while preserving the original JSON for writes.
    field.typed().copied().or_else(|| {
        let text = serde_json::from_str::<String>(field.raw_json()?).ok()?;
        text.trim().parse().ok()
    })
}

/// Lee un `.fsb`. Acepta objeto suelto o tupla `[id, bible, ...]`.
///
/// Si el objeto no trae `books`, el archivo igual abre y se reescribe igual.
/// El parse agrega un [`Diagnostic`]: un `.show` renombrado no queda en silencio.
pub fn parse_bible(bytes: &[u8]) -> Result<Parsed<BibleFile>, ParseError> {
    let mut parsed = read_bytes(bytes)?;
    note_missing_books(&mut parsed);
    Ok(parsed)
}

fn note_missing_books(parsed: &mut Parsed<BibleFile>) {
    let Some(bible) = parsed.value.bible().as_valid() else {
        return;
    };
    if matches!(bible.books, Presence::Value(_)) {
        return;
    }
    let show = bible.extra.contains_key("slides") || bible.extra.contains_key("layouts");
    let message = if show {
        "parece un .show abierto como .fsb: no tiene books"
    } else {
        "no tiene estructura de biblia: falta books"
    };
    parsed.diagnostics.push(Diagnostic {
        path: String::new(),
        kind: DiagnosticKind::TypeMismatch,
        message: message.to_owned(),
    });
}

/// Escribe el `.fsb` en JSON compacto, sin BOM.
pub fn write_bible(file: &BibleFile) -> Result<Vec<u8>, ParseError> {
    write_bytes(file)
}

impl Serialize for BibleFile {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Bare(bible) => bible.serialize(serializer),
            Self::Envelope {
                id,
                bible,
                extra_elements,
            } => {
                let len = 2 + extra_elements.len();
                let mut sequence = serializer.serialize_seq(Some(len))?;
                sequence.serialize_element(id)?;
                sequence.serialize_element(bible)?;
                for element in extra_elements {
                    sequence.serialize_element(element)?;
                }
                sequence.end()
            }
        }
    }
}

impl crate::diag::CollectDiagnostics for BibleFile {
    fn collect_diagnostics(&self, path: &str, out: &mut Vec<crate::diag::Diagnostic>) {
        match self {
            Self::Bare(bible) => bible.collect_diagnostics(path, out),
            Self::Envelope {
                id,
                bible,
                extra_elements,
            } => {
                id.collect_diagnostics(&crate::diag::join(path, "[0]"), out);
                bible.collect_diagnostics(path, out);
                for (index, element) in extra_elements.iter().enumerate() {
                    element.collect_diagnostics(
                        &crate::diag::join(path, &format!("[{}]", index + 2)),
                        out,
                    );
                }
            }
        }
    }
}

impl<'de> Deserialize<'de> for BibleFile {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Box::<serde_json::value::RawValue>::deserialize(deserializer)?;
        bible_from_token(raw.get()).map_err(de::Error::custom)
    }
}

fn bible_from_token(token: &str) -> Result<BibleFile, String> {
    let trimmed = token.trim_start();
    if trimmed.starts_with('{') {
        let bible: Lenient<Bible> =
            serde_json::from_str(token).map_err(|error| error.to_string())?;
        return Ok(BibleFile::Bare(bible));
    }
    if trimmed.starts_with('[') {
        let items: Vec<Box<serde_json::value::RawValue>> =
            serde_json::from_str(token).map_err(|error| error.to_string())?;
        if items.len() < 2 {
            return Err("el .fsb tupla necesita un id y una biblia".to_string());
        }
        let id: Lenient<String> =
            serde_json::from_str(items[0].get()).map_err(|error| error.to_string())?;
        let bible: Lenient<Bible> =
            serde_json::from_str(items[1].get()).map_err(|error| error.to_string())?;
        let mut extra_elements = Vec::new();
        for element in items.iter().skip(2) {
            let value: JsonValue =
                serde_json::from_str(element.get()).map_err(|error| error.to_string())?;
            extra_elements.push(value);
        }
        return Ok(BibleFile::Envelope {
            id,
            bible,
            extra_elements,
        });
    }
    Err("un .fsb tiene que ser un objeto o una tupla [id, biblia]".to_string())
}

collect_fields!(
    Bible,
    "id" => id,
    "name" => name,
    "metadata" => metadata,
    "copyright" => copyright,
    "books" => books,
);

collect_fields!(
    Book,
    "number" => number,
    "customName" => custom_name,
    "name" => name,
    "abbreviation" => abbreviation,
    "chapters" => chapters,
);

collect_fields!(
    Chapter,
    "number" => number,
    "verses" => verses,
);

collect_fields!(
    Verse,
    "number" => number,
    "value" => value,
    "text" => text,
);
