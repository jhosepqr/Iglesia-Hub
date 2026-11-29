//! Entero de FreeShow que tiene que sobrevivir a un token que no es `u64`.

use serde::de::{self, Deserialize, Deserializer, Unexpected};
use serde::ser::{Serialize, Serializer};
use serde_json::Value;
use serde_json::value::RawValue;
use std::fmt;

/// Campo que en el modelo es `u64` (`timestamps.created`, `timestamps.modified`,
/// `timestamps.used`, `chords[].pos`) pero en un archivo real puede traer un
/// token que no entra en ese tipo.
///
/// Decisión de `rust/1-model-show` (ARCHITECTURE §1.3, cerrada para este PR):
/// un `1.5` o un `-1` **no** es `ParseError` del documento. No se trunca a `1`
/// ni se convierte en `0`. El token original se guarda y, al serializar, se
/// reescribe byte a byte. Un entero sin signo, también por encima de 2^53,
/// queda en [`U64Field::Valid`] y se reescribe sin `.0`.
///
/// No usa `arbitrary_precision`. El token lo captura `serde_json::value::RawValue`
/// (`raw_value`), que es independiente de esa feature.
#[derive(Clone)]
pub enum U64Field {
    /// Token entero sin signo, sin punto ni exponente (`0`, `1700000000000`,
    /// `9007199254740993`).
    Valid(u64),
    /// Cualquier otro número JSON (`1.5`, `1.50`, `-1`, `1e2`). Se emite tal
    /// cual se leyó.
    Raw(Box<RawValue>),
}

impl U64Field {
    /// El entero, si el token era un `u64` canónico.
    #[must_use]
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Valid(value) => Some(*value),
            Self::Raw(_) => None,
        }
    }

    /// Texto JSON del token, si no era un `u64` canónico.
    #[must_use]
    pub fn raw_json(&self) -> Option<&str> {
        match self {
            Self::Valid(_) => None,
            Self::Raw(raw) => Some(raw.get()),
        }
    }
}

impl PartialEq for U64Field {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Valid(left), Self::Valid(right)) => left == right,
            (Self::Raw(left), Self::Raw(right)) => left.get() == right.get(),
            (Self::Valid(_), Self::Raw(_)) | (Self::Raw(_), Self::Valid(_)) => false,
        }
    }
}

impl Eq for U64Field {}

impl fmt::Debug for U64Field {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Valid(value) => formatter.debug_tuple("Valid").field(value).finish(),
            Self::Raw(raw) => formatter.debug_tuple("Raw").field(&raw.get()).finish(),
        }
    }
}

impl Serialize for U64Field {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Valid(value) => serializer.serialize_u64(*value),
            Self::Raw(raw) => raw.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for U64Field {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Box::<RawValue>::deserialize(deserializer)?;
        let token = raw.get();
        if let Some(value) = plain_u64(token) {
            return Ok(Self::Valid(value));
        }
        match serde_json::from_str::<Value>(token) {
            Ok(Value::Number(_)) => Ok(Self::Raw(raw)),
            _ => Err(de::Error::invalid_type(
                Unexpected::Other(token),
                &"un número JSON en un campo u64",
            )),
        }
    }
}

/// `true` solo para la grafía canónica de un `u64`: dígitos, sin signo, sin
/// punto, sin exponente y sin ceros a la izquierda (salvo el propio `0`).
fn plain_u64(token: &str) -> Option<u64> {
    let bytes = token.as_bytes();
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    if bytes.len() > 1 && bytes[0] == b'0' {
        return None;
    }
    token.parse().ok()
}
