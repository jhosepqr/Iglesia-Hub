//! Biblia (`.fsb`), alineada con `src/types/Bible.ts` y con lo que escribe
//! `saveScripture` en `src/electron/data/save.ts`.
//!
//! El archivo normal es `JSON.stringify([id, bible])`. `importFSB` también
//! acepta un objeto suelto (`bible[1] || bible`). Un `.show` objeto suelto
//! no entra por este parser: eso lo rechaza `parse_show`, que llega en #6.
//!
//! `verse.value` es el texto de antes de 1.3.0. Sigue en el struct. Lo que
//! este modelo no nombra vuelve en `extra`.
//!
//! Los escalares son [`crate::Open`]: un token de otro tipo no tira el
//! archivo. TODO(rust/1-model-show): cambiar ese alias por el `Lenient<T>`
//! de #6 al rebasear.

use crate::field::{Lenient, Open, OpenList, OpenMap};
use crate::read::{ParseError, read_json, write_json};
use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeSeq, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fmt;

/// Sobre de un `.fsb`.
#[derive(Debug, Clone, PartialEq)]
pub enum BibleFile {
    /// Objeto suelto. `importFSB` lo acepta.
    Bare(Lenient<Bible>),
    /// Tupla `[id, bible, ...]`. Los elementos de más se conservan.
    Envelope {
        id: Lenient<String>,
        bible: Lenient<Bible>,
        extra_elements: Vec<Value>,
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Bible {
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub id: Open<String>,
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub metadata: OpenMap<String>,
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub copyright: Open<String>,
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub books: OpenList<Book>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Libro. `customName` corrige nombres de XML que no cierran.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub number: Open<u64>,
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub custom_name: Open<String>,
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub abbreviation: Open<String>,
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub chapters: OpenList<Chapter>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Capítulo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub number: Open<u64>,
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub verses: OpenList<Verse>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Versículo. `value` es el campo pre 1.3.0; `text` es el actual.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Verse {
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub number: Open<u64>,
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub value: Open<String>,
    #[serde(default, skip_serializing_if = "crate::field::Presence::is_absent")]
    pub text: Open<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Lee un `.fsb`. Acepta objeto suelto o tupla `[id, bible, ...]`.
pub fn parse_bible(bytes: &[u8]) -> Result<BibleFile, ParseError> {
    read_json(bytes)
}

/// Escribe el `.fsb` en JSON compacto, sin BOM.
pub fn write_bible(file: &BibleFile) -> Result<Vec<u8>, ParseError> {
    write_json(file)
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

impl<'de> Deserialize<'de> for BibleFile {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(BibleFileVisitor)
    }
}

struct BibleFileVisitor;

impl<'de> Visitor<'de> for BibleFileVisitor {
    type Value = BibleFile;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("un objeto biblia o una tupla [id, biblia]")
    }

    fn visit_map<A>(self, map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let bible = Bible::deserialize(de::value::MapAccessDeserializer::new(map))?;
        Ok(BibleFile::Bare(Lenient::Typed(bible)))
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let id = match seq.next_element::<Lenient<String>>()? {
            Some(id) => id,
            None => {
                return Err(de::Error::custom(
                    "el .fsb tupla necesita un id y una biblia",
                ));
            }
        };
        let bible = match seq.next_element::<Lenient<Bible>>()? {
            Some(bible) => bible,
            None => {
                return Err(de::Error::custom(
                    "el .fsb tupla necesita un id y una biblia",
                ));
            }
        };
        let mut extra_elements = Vec::new();
        while let Some(element) = seq.next_element::<Value>()? {
            extra_elements.push(element);
        }
        Ok(BibleFile::Envelope {
            id,
            bible,
            extra_elements,
        })
    }
}
