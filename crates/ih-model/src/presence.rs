//! `null` y clave ausente no son lo mismo.

use serde::de::{Deserialize, Deserializer};
use serde::ser::{Serialize, Serializer};

/// Presencia de una clave en el JSON de FreeShow.
///
/// Una clave que faltaba no se escribe al serializar. Una clave que era
/// `null` vuelve a salir como `null`. Un `false`, un `0` o un `{}` que
/// estaban en el archivo siguen estando: no se usa `skip_serializing_if`
/// para «limpiar» esos valores, solo para la ausencia real.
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
