//! Valor que FreeShow no valida al leer.
//!
//! Un escalar, un mapa, una lista o un struct anidado puede llegar con otro
//! tipo JSON. El token lo captura `RawValue` (feature `raw_value`) y después
//! se decide si entra en `T`. Si no entra, el subárbol queda en `Raw` y se
//! reescribe byte a byte. No se usa `#[serde(untagged)]`: bufferiza en
//! `Content`, y con `flatten` + `arbitrary_precision` el número llega como
//! mapa.
//!
//! El motivo vive en la variante. No hay estado global durante el
//! `Deserialize`. Los [`crate::Diagnostic`] se arman después, recorriendo
//! el árbol ya tipado.

use crate::diag::DiagnosticKind;
use indexmap::IndexMap;
use serde::de::{self, Deserialize, DeserializeOwned, Deserializer, MapAccess, Visitor};
use serde::ser::{Serialize, Serializer};
use serde_json::value::RawValue;
use std::fmt;

/// `Valid` cuando el token es `T`. `Raw` conserva el texto JSON y el motivo.
/// `Duplicate` es un objeto con una clave repetida: queda el último valor,
/// armado desde los tokens crudos (un `1.50` no pasa por `Value`).
#[derive(Clone)]
pub enum Lenient<T> {
    /// El token era de tipo `T`.
    Valid(T),
    /// Otro JSON, o un número que no entra en el campo. Se reescribe tal cual.
    Raw {
        raw: Box<RawValue>,
        reason: DiagnosticKind,
    },
    /// Clave conocida repetida. `keys` son las que se pisaron. `value` es el
    /// `T` recuperado con last-wins, en el lugar de la primera aparición.
    Duplicate { value: T, keys: Vec<String> },
}

/// `timestamps.*` y `chords[].pos`. Un entero canónico es `Valid`; `1.5`,
/// `-1`, `1.50`, `1e2` y también un string o un bool quedan en `Raw`.
pub type U64Field = Lenient<u64>;

impl<T> Lenient<T> {
    /// Token original, si no era `T`.
    #[must_use]
    pub fn as_raw(&self) -> Option<&RawValue> {
        match self {
            Self::Valid(_) | Self::Duplicate { .. } => None,
            Self::Raw { raw, .. } => Some(raw),
        }
    }

    /// Texto JSON del token original, si no era `T`.
    #[must_use]
    pub fn raw_json(&self) -> Option<&str> {
        self.as_raw().map(RawValue::get)
    }

    /// El valor tipado, si el token era `T` o se recuperó con last-wins.
    /// Un `Raw` devuelve `None`. No entra en pánico.
    #[must_use]
    pub fn as_valid(&self) -> Option<&T> {
        match self {
            Self::Valid(value) | Self::Duplicate { value, .. } => Some(value),
            Self::Raw { .. } => None,
        }
    }
}

impl Lenient<u64> {
    /// El entero, si el token era un `u64` canónico.
    #[must_use]
    pub fn as_u64(&self) -> Option<u64> {
        self.as_valid().copied()
    }
}

impl Lenient<f64> {
    /// El ratio, si el token era un número finito.
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        self.as_valid().copied()
    }
}

impl Lenient<String> {
    /// El texto, si el token era un string JSON.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        self.as_valid().map(String::as_str)
    }
}

impl Lenient<bool> {
    /// El bool, si el token era `true` o `false`.
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        self.as_valid().copied()
    }
}

impl<T: PartialEq> PartialEq for Lenient<T> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Valid(left), Self::Valid(right)) => left == right,
            (
                Self::Raw {
                    raw: left,
                    reason: left_reason,
                },
                Self::Raw {
                    raw: right,
                    reason: right_reason,
                },
            ) => left.get() == right.get() && left_reason == right_reason,
            (
                Self::Duplicate {
                    value: left,
                    keys: left_keys,
                },
                Self::Duplicate {
                    value: right,
                    keys: right_keys,
                },
            ) => left == right && left_keys == right_keys,
            (
                Self::Valid(_) | Self::Raw { .. } | Self::Duplicate { .. },
                Self::Valid(_) | Self::Raw { .. } | Self::Duplicate { .. },
            ) => false,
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
            Self::Raw { raw, reason } => formatter
                .debug_struct("Raw")
                .field("raw", &raw.get())
                .field("reason", reason)
                .finish(),
            Self::Duplicate { value, keys } => formatter
                .debug_struct("Duplicate")
                .field("value", value)
                .field("keys", keys)
                .finish(),
        }
    }
}

impl<T: Serialize> Serialize for Lenient<T> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Valid(value) | Self::Duplicate { value, .. } => value.serialize(serializer),
            Self::Raw { raw, .. } => raw.serialize(serializer),
        }
    }
}

impl<'de, T> Deserialize<'de> for Lenient<T>
where
    T: DeserializeOwned + 'static,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        // `RawValue` es el visitor que conserva el token (`1.50` no pasa a
        // `1.5`). Un `visit_f64` propio perdería esa grafía.
        let raw = Box::<RawValue>::deserialize(deserializer)?;
        interpret(raw)
    }
}

/// Lee el objeto show de la tupla. Un token que no es ese objeto es error:
/// no queda `Raw` en la raíz. Una clave repetida se recupera en ese objeto.
pub(crate) fn read_show_object<T, E>(raw: Box<RawValue>) -> Result<(T, Vec<String>), E>
where
    T: DeserializeOwned + 'static,
    E: de::Error,
{
    match interpret(raw)? {
        Lenient::Valid(value) => Ok((value, Vec::new())),
        Lenient::Duplicate { value, keys } => Ok((value, keys)),
        Lenient::Raw { raw, .. } => Err(E::custom(format!(
            "invalid type: expected a show object, got {}",
            raw.get()
        ))),
    }
}

fn interpret<T, E>(raw: Box<RawValue>) -> Result<Lenient<T>, E>
where
    T: DeserializeOwned + 'static,
    E: de::Error,
{
    match serde_json::from_str::<T>(raw.get()) {
        Ok(value) => Ok(Lenient::Valid(value)),
        Err(error) => {
            let message = error.to_string();
            if let Some(kept) = keep_despite_fatal::<T, E>(&message, &raw) {
                return kept;
            }
            if message.contains("duplicate field") {
                return recover_duplicate(raw.get());
            }
            let reason = reason_for(raw.get(), &message);
            Ok(Lenient::Raw { raw, reason })
        }
    }
}

fn recover_duplicate<T, E>(token: &str) -> Result<Lenient<T>, E>
where
    T: DeserializeOwned,
    E: de::Error,
{
    let (rewritten, keys) = match dedupe_object(token) {
        Ok(deduped) if !deduped.1.is_empty() => deduped,
        Ok(_) | Err(_) => {
            return Err(E::custom("duplicate field"));
        }
    };
    match serde_json::from_str::<T>(&rewritten) {
        Ok(value) => Ok(Lenient::Duplicate { value, keys }),
        Err(error) => {
            let message = error.to_string();
            if is_fatal(&message) || message.contains("duplicate field") {
                Err(E::custom(message))
            } else {
                // El objeto deduplicado sigue sin ser `T`. Se conserva el
                // token original, grafía incluida.
                let raw = RawValue::from_string(token.to_owned()).map_err(E::custom)?;
                Ok(Lenient::Raw {
                    raw,
                    reason: reason_for(token, &message),
                })
            }
        }
    }
}

fn reason_for(token: &str, message: &str) -> DiagnosticKind {
    if looks_like_number(token) && message.contains("expected u64") {
        DiagnosticKind::RawFallback
    } else if message.contains("invalid type") {
        DiagnosticKind::TypeMismatch
    } else {
        DiagnosticKind::RawFallback
    }
}

fn looks_like_number(token: &str) -> bool {
    let mut chars = token.chars();
    match chars.next() {
        Some(character) if character.is_ascii_digit() => true,
        Some('-') => chars
            .next()
            .is_some_and(|character| character.is_ascii_digit() || character == '.'),
        Some(_) | None => false,
    }
}

/// `1e400` en un `f64` sigue siendo error de sintaxis (M11). El mismo texto
/// en un `u64` (`34000e0040000`) se conserva: no es un ratio.
fn keep_despite_fatal<T: 'static, E: de::Error>(
    message: &str,
    raw: &RawValue,
) -> Option<Result<Lenient<T>, E>> {
    if !is_fatal(message) {
        return None;
    }
    if message.contains("number out of range")
        && std::any::TypeId::of::<T>() == std::any::TypeId::of::<u64>()
        && looks_like_number(raw.get())
    {
        return Some(Ok(Lenient::Raw {
            raw: RawValue::from_string(raw.get().to_owned()).ok()?,
            reason: DiagnosticKind::RawFallback,
        }));
    }
    Some(Err(E::custom(message)))
}

/// Un surrogate suelto, un escape cortado o un `1e400` no son "otro tipo":
/// el documento falla. El texto lo clasifica `map_json_error`.
fn is_fatal(message: &str) -> bool {
    message.contains("surrogate")
        || message.contains("unexpected end of hex escape")
        || message.contains("number out of range")
        || message.contains("invalid escape")
        || message.contains("trailing")
        || message.contains("EOF while parsing")
}

pub(crate) struct OwnedRaw {
    pub(crate) fields: IndexMap<String, Box<RawValue>>,
    pub(crate) keys: Vec<String>,
}

pub(crate) fn take_field<T, E>(
    fields: &mut IndexMap<String, Box<RawValue>>,
    key: &str,
) -> Result<T, E>
where
    T: DeserializeOwned + Default,
    E: de::Error,
{
    match fields.shift_remove(key) {
        None => Ok(T::default()),
        Some(raw) => serde_json::from_str(raw.get()).map_err(E::custom),
    }
}

fn dedupe_object(token: &str) -> Result<(String, Vec<String>), serde_json::Error> {
    let mut deserializer = serde_json::Deserializer::from_str(token);
    let owned = OwnedRaw::deserialize(&mut deserializer)?;
    deserializer.end()?;
    let rewritten = owned.rebuild()?;
    Ok((rewritten, owned.keys))
}

impl OwnedRaw {
    fn rebuild(&self) -> Result<String, serde_json::Error> {
        let mut out = String::from('{');
        for (index, (key, value)) in self.fields.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&serde_json::to_string(key)?);
            out.push(':');
            out.push_str(value.get());
        }
        out.push('}');
        Ok(out)
    }
}

impl<'de> Deserialize<'de> for OwnedRaw {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(OwnedRawVisitor)
    }
}

/// Campo que FreeShow puede omitir. Apunta al [`Lenient`] de este módulo.
pub type Open<T> = crate::presence::Presence<Lenient<T>>;

/// Lista que no tira el archivo si el JSON no es un array, ni si un
/// elemento no cierra con `T`.
pub type OpenList<T> = crate::presence::Presence<Lenient<Vec<Lenient<T>>>>;

/// Mapa `id → documento`. Una entrada de otro tipo queda en `Raw` y el
/// resto del mapa se lee igual.
pub type OpenMap<T> = crate::presence::Presence<Lenient<IndexMap<String, Lenient<T>>>>;

/// Campo `any`. Un número queda como entero si el JSON lo era.
pub type OpenAny = crate::presence::Presence<crate::json_value::JsonValue>;

macro_rules! collect_fields {
    ($ty:ty, $($json:literal => $field:ident),* $(,)?) => {
        impl $crate::diag::CollectDiagnostics for $ty {
            fn collect_diagnostics(&self, path: &str, out: &mut Vec<$crate::diag::Diagnostic>) {
                $(
                    self.$field.collect_diagnostics(&$crate::diag::join(path, $json), out);
                )*
                self.extra.collect_diagnostics(path, out);
            }
        }

        // `flatten` rechaza un número fuera de rango antes de entregar el
        // token. Se lee el objeto como tokens crudos y cada campo se parsea
        // solo. Una clave conocida repetida sigue siendo `duplicate field`.
        impl<'de> serde::Deserialize<'de> for $ty {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                let owned = $crate::lenient::OwnedRaw::deserialize(deserializer)?;
                let known = [$($json),*];
                let duplicates: Vec<&str> = owned
                    .keys
                    .iter()
                    .filter(|key| known.contains(&key.as_str()))
                    .map(String::as_str)
                    .collect();
                if !duplicates.is_empty() {
                    return Err(serde::de::Error::custom(format!(
                        "duplicate field {}",
                        duplicates.join(", ")
                    )));
                }
                let mut fields = owned.fields;
                Ok(Self {
                    $($field: $crate::lenient::take_field(&mut fields, $json)?,)*
                    extra: $crate::json_value::extra_from_rest(fields)?,
                })
            }
        }
    };
}

pub(crate) use collect_fields;

struct OwnedRawVisitor;

impl<'de> Visitor<'de> for OwnedRawVisitor {
    type Value = OwnedRaw;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("un objeto JSON")
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut fields = IndexMap::new();
        let mut keys = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            let value: Box<RawValue> = map.next_value()?;
            if fields.contains_key(&key) && !keys.contains(&key) {
                keys.push(key.clone());
            }
            fields.insert(key, value);
        }
        Ok(OwnedRaw { fields, keys })
    }
}
