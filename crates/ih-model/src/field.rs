//! Presencia de una clave y escalar que no tira el archivo.
//!
//! `Presence<T>` separa clave ausente de `null`. `Lenient<T>` es el contrato
//! que el usuario pidió para un campo cuyo JSON no cierra con `T`: se guarda
//! el token y se reescribe igual, byte a byte.
//!
//! TODO(rust/1-model-show): en `origin/rust/1-model-show` (punta revisada
//! `5ef7341b`) no hay un `Lenient<T>` genérico. Está `U64Field`, que solo
//! tolera números, y un string en un `u64` sigue siendo error de todo el
//! documento. Este módulo no copia ese archivo. Cuando #6 publique
//! `Lenient<T>` (y el last-wins de claves duplicadas), hay que borrar esta
//! copia y usar la de allá. Los escalares de la biblioteca están envueltos
//! en [`Open`], que es `Presence<Lenient<T>>`.

use indexmap::IndexMap;
use serde::de::{self, Deserialize, DeserializeOwned, Deserializer};
use serde::ser::{Serialize, Serializer};
use serde_json::Value;
use serde_json::value::RawValue;
use std::fmt;

/// Presencia de una clave en el JSON de FreeShow.
///
/// Una clave que faltaba no se escribe. Una clave que era `null` vuelve a
/// salir como `null`. Un `false`, un `0` o un `{}` que estaban en el archivo
/// siguen estando: no se usa `skip_serializing_if` para «limpiar» esos
/// valores, solo para la ausencia real.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Presence<T> {
    /// La clave no estaba en el objeto.
    #[default]
    Absent,
    /// La clave estaba y el valor era `null`.
    Null,
    /// La clave estaba con un valor.
    Value(T),
}

impl<T> Presence<T> {
    /// `true` solo cuando la clave no vino en el JSON.
    #[must_use]
    pub fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }

    /// El valor, si la clave estaba y no era `null`.
    #[must_use]
    pub fn as_ref(&self) -> Option<&T> {
        match self {
            Self::Value(value) => Some(value),
            Self::Absent | Self::Null => None,
        }
    }
}

impl<T> Presence<Lenient<T>> {
    /// El valor tipado, si la clave estaba y el token cerraba con `T`.
    #[must_use]
    pub fn typed(&self) -> Option<&T> {
        match self {
            Self::Value(Lenient::Typed(value)) => Some(value),
            Self::Absent | Self::Null | Self::Value(Lenient::Raw(_)) => None,
        }
    }

    /// Texto JSON del token, si la clave estaba y no cerraba con `T`.
    #[must_use]
    pub fn raw_json(&self) -> Option<&str> {
        match self {
            Self::Value(Lenient::Raw(raw)) => Some(raw.get()),
            Self::Absent | Self::Null | Self::Value(Lenient::Typed(_)) => None,
        }
    }
}

impl<T: Serialize> Serialize for Presence<T> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            // Ausente no debería llegar: el campo usa `skip_serializing_if`.
            // Si llega, es `null` y no una clave inventada en silencio.
            Self::Absent | Self::Null => serializer.serialize_none(),
            Self::Value(value) => value.serialize(serializer),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Presence<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        // Solo se llama cuando la clave existe. `null` → `None` de `Option`.
        // La clave ausente la resuelve `#[serde(default)]` como `Absent`.
        match Option::<T>::deserialize(deserializer)? {
            Some(value) => Ok(Self::Value(value)),
            None => Ok(Self::Null),
        }
    }
}

/// Escalar o subárbol cuyo token se conserva si no entra en `T`.
///
/// Un `1.5` o un `-1` en un `u64` no tira el archivo: queda en [`Lenient::Raw`]
/// y al serializar sale el mismo texto. Un entero canónico queda en
/// [`Lenient::Typed`] y se reescribe sin `.0`.
///
/// No usa `arbitrary_precision`. El token lo captura `serde_json::value::RawValue`.
#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
pub enum Lenient<T> {
    /// El token deserializó como `T`.
    Typed(T),
    /// Cualquier otro JSON. Se emite tal cual se leyó.
    Raw(Box<RawValue>),
}

impl<T> Lenient<T> {
    /// El valor, si el token cerraba con `T`.
    #[must_use]
    pub fn as_typed(&self) -> Option<&T> {
        match self {
            Self::Typed(value) => Some(value),
            Self::Raw(_) => None,
        }
    }

    /// Texto JSON del token, si no cerraba con `T`.
    #[must_use]
    pub fn raw_json(&self) -> Option<&str> {
        match self {
            Self::Typed(_) => None,
            Self::Raw(raw) => Some(raw.get()),
        }
    }
}

impl<T: PartialEq> PartialEq for Lenient<T> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Typed(left), Self::Typed(right)) => left == right,
            (Self::Raw(left), Self::Raw(right)) => left.get() == right.get(),
            (Self::Typed(_), Self::Raw(_)) | (Self::Raw(_), Self::Typed(_)) => false,
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for Lenient<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Typed(value) => formatter.debug_tuple("Typed").field(value).finish(),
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
            Self::Typed(value) => value.serialize(serializer),
            Self::Raw(raw) => raw.serialize(serializer),
        }
    }
}

impl<'de, T> Deserialize<'de> for Lenient<T>
where
    T: DeserializeOwned,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Box::<RawValue>::deserialize(deserializer)?;
        match serde_json::from_str::<T>(raw.get()) {
            Ok(value) => Ok(Self::Typed(value)),
            // Un surrogate suelto no es «otro tipo»: no entra en un `String`.
            // Se propaga para que el archivo sea `ParseError::Encoding`.
            Err(error) => {
                let message = error.to_string();
                if crate::read::is_lone_surrogate(&message) {
                    Err(de::Error::custom(message))
                } else {
                    Ok(Self::Raw(raw))
                }
            }
        }
    }
}

/// Campo de objeto que FreeShow puede omitir.
///
/// `Absent` no se escribe. `Null` sale como `null`. `Value::Typed` es el
/// escalar. `Value::Raw` es un token de otro tipo, reescrito igual.
///
/// TODO(rust/1-model-show): al rebasear sobre #6, este alias tiene que
/// apuntar al `Lenient<T>` de esa rama (y a `Presence<T>` si el de allá
/// reemplaza al de este archivo).
pub type Open<T> = Presence<Lenient<T>>;

/// Lista que no tira el archivo si el JSON no es un array, ni si un
/// elemento no cierra con `T`.
pub type OpenList<T> = Presence<Lenient<Vec<Lenient<T>>>>;

/// Mapa `id → documento`. Una clave con un valor de otro tipo queda en
/// `Raw` y el resto del mapa se lee igual.
pub type OpenMap<T> = Presence<Lenient<IndexMap<String, Lenient<T>>>>;

/// Campo `any` de TypeScript. Un número queda como entero si el JSON lo era
/// (`Value` no le pone `.0`). `null` y la clave ausente siguen siendo distintos.
pub type OpenAny = Presence<Value>;
