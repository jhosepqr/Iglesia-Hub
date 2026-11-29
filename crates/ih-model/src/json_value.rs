//! JSON de `extra` y de los campos `any`.
//!
//! Al guardar, un entero que entró en `u64` o `i64` sale con `to_string()`.
//! Un `f64` sale como `JSON.stringify`. Si el token no entra en `f64`
//! (`34000e0040000`), el subárbol que lo contiene queda en crudo y se
//! reescribe byte a byte. `#[serde(flatten)]` no sirve para eso: bufferiza
//! el número y rechaza el archivo antes de que este tipo lo vea. El objeto se
//! lee aparte, campo por campo, desde tokens crudos.

use crate::diag::{CollectDiagnostics, Diagnostic, DiagnosticKind, join, key_segment};
use crate::js_format::js_number_token;
use indexmap::IndexMap;
use serde::de::{self, Deserialize, Deserializer};
use serde::ser::{Serialize, SerializeMap, SerializeSeq, Serializer};
use serde_json::value::RawValue;
use serde_json::{Number, Value};
use std::ops::Index;

/// Valor JSON que FreeShow deja pasar en `extra` o en un campo `any`.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    /// El token entero entró en `serde_json::Value`.
    Value(Value),
    /// Un número que no entra en `f64`. El texto es el token original.
    Raw(String),
    /// Array partido porque algún número de adentro no entra en `f64`.
    Array(Vec<JsonValue>),
    /// Objeto partido por el mismo motivo. El orden es el del archivo.
    Object(IndexMap<String, JsonValue>),
}

impl JsonValue {
    #[must_use]
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Value(value) => value.as_u64(),
            Self::Raw(_) | Self::Array(_) | Self::Object(_) => None,
        }
    }

    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Value(value) => value.as_i64(),
            Self::Raw(_) | Self::Array(_) | Self::Object(_) => None,
        }
    }

    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Value(value) => value.as_f64(),
            Self::Raw(_) | Self::Array(_) | Self::Object(_) => None,
        }
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Value(value) => value.as_str(),
            Self::Raw(_) | Self::Array(_) | Self::Object(_) => None,
        }
    }

    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Value(value) => value.as_bool(),
            Self::Raw(_) | Self::Array(_) | Self::Object(_) => None,
        }
    }

    /// La clave en un objeto, si está. Un escalar, un array, un crudo o una
    /// clave que no está devuelven `None`. No entra en pánico.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            Self::Object(map) => map.get(key),
            Self::Value(_) | Self::Raw(_) | Self::Array(_) => None,
        }
    }
}

impl From<Value> for JsonValue {
    fn from(value: Value) -> Self {
        promote(value)
    }
}

impl<'de> Deserialize<'de> for JsonValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Box::<RawValue>::deserialize(deserializer)?;
        parse_json_value(raw.get()).map_err(de::Error::custom)
    }
}

impl Serialize for JsonValue {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Value(value) => JsWritten(value).serialize(serializer),
            Self::Raw(token) => write_raw(token, serializer),
            Self::Array(items) => {
                let mut sequence = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    sequence.serialize_element(item)?;
                }
                sequence.end()
            }
            Self::Object(map) => {
                let mut object = serializer.serialize_map(Some(map.len()))?;
                for (key, value) in map {
                    object.serialize_entry(key, value)?;
                }
                object.end()
            }
        }
    }
}

impl CollectDiagnostics for JsonValue {
    fn collect_diagnostics(&self, path: &str, out: &mut Vec<Diagnostic>) {
        match self {
            Self::Value(_) => {}
            Self::Raw(_) => out.push(Diagnostic {
                path: path.to_owned(),
                kind: DiagnosticKind::NumberOutOfRange,
                message: DiagnosticKind::NumberOutOfRange.to_string(),
            }),
            Self::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    item.collect_diagnostics(&join(path, &format!("[{index}]")), out);
                }
            }
            Self::Object(map) => {
                for (key, value) in map {
                    value.collect_diagnostics(&join(path, &key_segment(key)), out);
                }
            }
        }
    }
}

impl PartialEq<Value> for JsonValue {
    fn eq(&self, other: &Value) -> bool {
        match self {
            Self::Value(value) => value == other,
            Self::Raw(_) | Self::Array(_) | Self::Object(_) => false,
        }
    }
}

impl PartialEq<JsonValue> for Value {
    fn eq(&self, other: &JsonValue) -> bool {
        other == self
    }
}

impl PartialEq<&str> for JsonValue {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == Some(*other)
    }
}

impl PartialEq<bool> for JsonValue {
    fn eq(&self, other: &bool) -> bool {
        self.as_bool() == Some(*other)
    }
}

impl Index<&str> for JsonValue {
    type Output = Value;

    /// Una clave que no está, o un valor que no es un objeto de escalares,
    /// devuelve `null`. No entra en pánico. `get` es el que distingue ausencia.
    fn index(&self, index: &str) -> &Value {
        static NULL: Value = Value::Null;
        match self.get(index) {
            Some(Self::Value(value)) => value,
            Some(Self::Raw(_) | Self::Array(_) | Self::Object(_)) | None => &NULL,
        }
    }
}

impl PartialEq<i32> for JsonValue {
    fn eq(&self, other: &i32) -> bool {
        self.as_i64() == Some(i64::from(*other))
    }
}

pub(crate) fn extra_from_rest<E>(
    fields: IndexMap<String, Box<RawValue>>,
) -> Result<IndexMap<String, JsonValue>, E>
where
    E: de::Error,
{
    let mut extra = IndexMap::with_capacity(fields.len());
    for (key, raw) in fields {
        let value = parse_json_value(raw.get()).map_err(E::custom)?;
        extra.insert(key, value);
    }
    Ok(extra)
}

fn parse_json_value(token: &str) -> Result<JsonValue, serde_json::Error> {
    match serde_json::from_str::<Value>(token) {
        Ok(value) => Ok(promote(value)),
        Err(error) if error.to_string().contains("number out of range") => {
            recover_out_of_range(token)
        }
        Err(error) => Err(error),
    }
}

/// Objetos y arrays quedan en las variantes que `get` puede recorrer. Un
/// `Value::Object` no puede prestar un `&JsonValue`.
fn promote(value: Value) -> JsonValue {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            JsonValue::Value(value)
        }
        Value::Array(items) => JsonValue::Array(items.into_iter().map(promote).collect()),
        Value::Object(map) => {
            let mut object = IndexMap::with_capacity(map.len());
            for (key, child) in map {
                object.insert(key, promote(child));
            }
            JsonValue::Object(object)
        }
    }
}

fn recover_out_of_range(token: &str) -> Result<JsonValue, serde_json::Error> {
    let trimmed = token.trim();
    if trimmed.starts_with('{') {
        let map: IndexMap<String, Box<RawValue>> = serde_json::from_str(trimmed)?;
        let mut object = IndexMap::with_capacity(map.len());
        for (key, raw) in map {
            object.insert(key, parse_json_value(raw.get())?);
        }
        Ok(JsonValue::Object(object))
    } else if trimmed.starts_with('[') {
        let items: Vec<Box<RawValue>> = serde_json::from_str(trimmed)?;
        let mut values = Vec::with_capacity(items.len());
        for raw in items {
            values.push(parse_json_value(raw.get())?);
        }
        Ok(JsonValue::Array(values))
    } else {
        // Confirma que el token es un valor JSON antes de guardarlo.
        let _ = RawValue::from_string(trimmed.to_owned())?;
        Ok(JsonValue::Raw(trimmed.to_owned()))
    }
}

struct JsWritten<'a>(&'a Value);

impl Serialize for JsWritten<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self.0 {
            Value::Null => serializer.serialize_unit(),
            Value::Bool(value) => serializer.serialize_bool(*value),
            Value::Number(number) => write_number(number, serializer),
            Value::String(value) => serializer.serialize_str(value),
            Value::Array(items) => {
                let mut sequence = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    sequence.serialize_element(&JsWritten(item))?;
                }
                sequence.end()
            }
            Value::Object(map) => {
                let mut object = serializer.serialize_map(Some(map.len()))?;
                for (key, value) in map {
                    object.serialize_entry(key, &JsWritten(value))?;
                }
                object.end()
            }
        }
    }
}

fn write_number<S>(number: &Number, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    write_raw(&js_number_token(number), serializer)
}

fn write_raw<S>(token: &str, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let raw = RawValue::from_string(token.to_owned()).map_err(serde::ser::Error::custom)?;
    raw.serialize(serializer)
}
