//! Escalar que FreeShow no valida al leer.
//!
//! JS abre el archivo igual si `meta.CCLI` viene como número o si `private`
//! viene como string. Un `#[serde(untagged)]` no sirve: bufferiza en
//! `Content`, y con `flatten` + `arbitrary_precision` el número llega como
//! mapa. El token lo captura `RawValue` (feature `raw_value`) y después se
//! decide si entra en `T`.

use serde::de::{self, Deserialize, Deserializer};
use serde::ser::{Serialize, Serializer};
use serde_json::value::RawValue;
use std::fmt;

/// `Valid` cuando el token es `T`. `Raw` con el texto JSON original en
/// cualquier otro caso, y al serializar sale byte a byte igual.
#[derive(Clone)]
pub enum Lenient<T> {
    /// El token era de tipo `T`.
    Valid(T),
    /// Cualquier otro JSON. Se reescribe tal cual se leyó.
    Raw(Box<RawValue>),
}

/// `timestamps.*` y `chords[].pos`. Un entero canónico es `Valid`; `1.5`,
/// `-1`, `1.50`, `1e2` y también un string o un bool quedan en `Raw`.
pub type U64Field = Lenient<u64>;

impl<T> Lenient<T> {
    /// Token original, si no era `T`.
    #[must_use]
    pub fn raw_json(&self) -> Option<&str> {
        match self {
            Self::Valid(_) => None,
            Self::Raw(raw) => Some(raw.get()),
        }
    }

    /// El valor, si el token era `T`.
    #[must_use]
    pub fn as_valid(&self) -> Option<&T> {
        match self {
            Self::Valid(value) => Some(value),
            Self::Raw(_) => None,
        }
    }
}

impl Lenient<u64> {
    /// El entero, si el token era un `u64` canónico.
    #[must_use]
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Valid(value) => Some(*value),
            Self::Raw(_) => None,
        }
    }
}

impl Lenient<f64> {
    /// El ratio, si el token era un número finito.
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Valid(value) => Some(*value),
            Self::Raw(_) => None,
        }
    }
}

impl Lenient<String> {
    /// El texto, si el token era un string JSON.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Valid(value) => Some(value.as_str()),
            Self::Raw(_) => None,
        }
    }
}

impl Lenient<bool> {
    /// El bool, si el token era `true` o `false`.
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Valid(value) => Some(*value),
            Self::Raw(_) => None,
        }
    }
}

impl<T: PartialEq> PartialEq for Lenient<T> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Valid(left), Self::Valid(right)) => left == right,
            (Self::Raw(left), Self::Raw(right)) => left.get() == right.get(),
            (Self::Valid(_), Self::Raw(_)) | (Self::Raw(_), Self::Valid(_)) => false,
        }
    }
}

impl<T> fmt::Debug for Lenient<T>
where
    T: fmt::Debug,
{
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Valid(value) => formatter.debug_tuple("Valid").field(value).finish(),
            Self::Raw(raw) => formatter.debug_tuple("Raw").field(&raw.get()).finish(),
        }
    }
}

impl<T: Serialize> Serialize for Lenient<T> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Valid(value) => value.serialize(serializer),
            Self::Raw(raw) => raw.serialize(serializer),
        }
    }
}

impl<'de, T: LooseScalar> Deserialize<'de> for Lenient<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        // `RawValue` es el visitor que conserva el token (`1.50` no pasa a
        // `1.5`). Un `visit_f64` propio perdería esa grafía.
        let raw = Box::<RawValue>::deserialize(deserializer)?;
        match T::from_token(raw.get()) {
            TokenRead::Valid(value) => Ok(Self::Valid(value)),
            TokenRead::KeepRaw => Ok(Self::Raw(raw)),
            TokenRead::Invalid(message) => Err(de::Error::custom(message)),
        }
    }
}

pub(crate) enum TokenRead<T> {
    Valid(T),
    /// Otro tipo JSON. Se guarda el token.
    KeepRaw,
    /// El token pretende ser `T` pero no es JSON válido (surrogate suelto,
    /// escape cortado, `1e400`). El documento falla.
    Invalid(String),
}

/// Cómo se reconoce el token de cada escalar. Privado: el modelo solo
/// instancia `Lenient` para estos cuatro.
pub(crate) trait LooseScalar: Sized {
    fn from_token(token: &str) -> TokenRead<Self>;
}

impl LooseScalar for u64 {
    fn from_token(token: &str) -> TokenRead<Self> {
        match plain_u64(token) {
            Some(value) => TokenRead::Valid(value),
            None => TokenRead::KeepRaw,
        }
    }
}

impl LooseScalar for f64 {
    fn from_token(token: &str) -> TokenRead<Self> {
        match serde_json::from_str::<f64>(token) {
            Ok(value) if value.is_finite() => TokenRead::Valid(value),
            Ok(_) => TokenRead::KeepRaw,
            Err(error) => {
                let message = error.to_string();
                // `1e400` no es un tipo equivocado: el parser de JSON lo
                // rechaza. Sigue siendo error de sintaxis (JS lo leería
                // como Infinity; eso queda en BUGS.md).
                if message.contains("number out of range") {
                    TokenRead::Invalid(message)
                } else {
                    TokenRead::KeepRaw
                }
            }
        }
    }
}

impl LooseScalar for bool {
    fn from_token(token: &str) -> TokenRead<Self> {
        match token {
            "true" => TokenRead::Valid(true),
            "false" => TokenRead::Valid(false),
            _ => TokenRead::KeepRaw,
        }
    }
}

impl LooseScalar for String {
    fn from_token(token: &str) -> TokenRead<Self> {
        if !token.starts_with('"') {
            return TokenRead::KeepRaw;
        }
        match serde_json::from_str::<String>(token) {
            Ok(value) => TokenRead::Valid(value),
            // `\uD800` suelto o un escape inválido. No es "otro tipo": el
            // token es un string que JSON no acepta.
            Err(error) => TokenRead::Invalid(error.to_string()),
        }
    }
}

/// Grafía canónica de un `u64`: dígitos, sin signo, sin punto, sin exponente
/// y sin ceros a la izquierda (salvo el propio `0`).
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
