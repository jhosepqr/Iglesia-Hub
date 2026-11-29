//! Lectura de un JSON de FreeShow. Sin I/O de disco.
//!
//! El error es [`ParseError`]. El camino de parseo no usa `unwrap` ni
//! `expect`. Un archivo vacío o ilegible no se borra: estas funciones no
//! escriben.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::error::Category;
use serde_json::{Number, Value};
use std::cell::RefCell;
use thiserror::Error;

/// Un parse que abrió el archivo, con lo que no se pudo tipar.
///
/// `degraded` no vacía el archivo. Es el aviso para la UI y para QA: una
/// clave repetida que se quedó con la última, o un token que sigue en
/// `Lenient::Raw`. Un `null` no entra: FreeShow lo usa como valor.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed<T> {
    pub value: T,
    pub degraded: Vec<Degraded>,
}

/// Algo que se leyó, pero no como el tipo del modelo.
///
/// `path` es el campo que nombró serde (`name`). Vacío si el mensaje no
/// trae un campo: el deserializador derivado no tiene el JSON pointer
/// desde la raíz. El pointer completo, si hace falta, entra con el
/// `Lenient` único del #6.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Degraded {
    pub path: String,
    pub reason: String,
}

thread_local! {
    static NOTES: RefCell<Option<Vec<Degraded>>> = const { RefCell::new(None) };
}

pub(crate) fn note_degraded(path: String, reason: String) {
    NOTES.with(|slot| {
        if let Some(notes) = slot.borrow_mut().as_mut() {
            notes.push(Degraded { path, reason });
        }
    });
}

/// Fallo al leer un archivo de la biblioteca. El archivo en disco no se toca.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// Bytes vacíos o solo espacios. No se borra el archivo (Electron sí
    /// borra un `settings.json` ilegible, en `checkStores`).
    #[error("el archivo está vacío")]
    Empty { path: Option<String> },

    /// JSON truncado o inválido. El modo estricto no corta en `}}]`.
    /// El rescate compatible entra con #6; este parser no lo aplica.
    #[error("JSON inválido: {message}")]
    Syntax {
        message: String,
        line: Option<usize>,
        column: Option<usize>,
        path: Option<String>,
    },

    /// UTF-16, UTF-8 inválido o un surrogate suelto. No se adivina el encoding.
    #[error("encoding no soportado: {message}")]
    Encoding {
        message: String,
        path: Option<String>,
    },

    /// JSON bien formado que no es el documento (un número suelto donde
    /// esperamos un objeto o una tupla de biblia).
    #[error("el archivo no tiene la forma esperada: {message}")]
    Shape {
        message: String,
        line: Option<usize>,
        column: Option<usize>,
        path: Option<String>,
    },
}

impl ParseError {
    pub(crate) fn empty() -> Self {
        Self::Empty { path: None }
    }

    pub(crate) fn encoding(message: impl Into<String>) -> Self {
        Self::Encoding {
            message: message.into(),
            path: None,
        }
    }
}

/// Dos documentos son compatibles si su JSON es semánticamente equivalente.
///
/// - Objetos: mismas claves, sin importar el orden.
/// - Arrays: mismo largo y mismo orden.
/// - Números: por valor, no por la grafía. `1` y `1.0` son el mismo valor.
///   Si uno es entero y el otro `f64`, los dos se convierten a `f64` y se
///   comparan. Dos enteros se comparan exactos: `9007199254740993` no es
///   `9007199254740992`, aunque los dos caigan en el mismo `f64`.
/// - Strings: code points. No se normaliza Unicode.
/// - `null` y clave ausente no son iguales (son objetos con claves distintas).
#[must_use]
pub fn semantic_eq(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(left), Value::Bool(right)) => left == right,
        (Value::Number(left), Value::Number(right)) => numbers_eq(left, right),
        (Value::String(left), Value::String(right)) => left == right,
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right.iter())
                    .all(|(left, right)| semantic_eq(left, right))
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(key, value)| {
                    right
                        .get(key)
                        .is_some_and(|other| semantic_eq(value, other))
                })
        }
        (left, right) => {
            // El tag exhaustivo obliga a mirar este brazo si `Value` gana
            // una variante. Acá los tipos ya no coinciden.
            let _ = value_tag(left);
            let _ = value_tag(right);
            false
        }
    }
}

fn value_tag(value: &Value) -> u8 {
    match value {
        Value::Null => 0,
        Value::Bool(_) => 1,
        Value::Number(_) => 2,
        Value::String(_) => 3,
        Value::Array(_) => 4,
        Value::Object(_) => 5,
    }
}

fn numbers_eq(left: &Number, right: &Number) -> bool {
    if !left.is_f64() && !right.is_f64() {
        return left.as_u64() == right.as_u64() && left.as_i64() == right.as_i64();
    }
    match (left.as_f64(), right.as_f64()) {
        (Some(left), Some(right)) => left == right,
        (None, _) | (_, None) => false,
    }
}

/// Parsea `bytes` como `T`. Quita el BOM UTF-8. No escribe.
///
/// Los avisos salen de este parse, no de uno anidado: cada llamada
/// reemplaza la lista.
pub(crate) fn read_json<T: DeserializeOwned>(bytes: &[u8]) -> Result<Parsed<T>, ParseError> {
    let prepared = prepare(bytes)?;
    NOTES.with(|slot| {
        *slot.borrow_mut() = Some(Vec::new());
        let value = serde_json::from_slice(prepared).map_err(map_json_error);
        let degraded = slot.borrow_mut().take().unwrap_or_default();
        value.map(|value| Parsed { value, degraded })
    })
}

/// JSON compacto, sin BOM y sin newline final. Misma familia que
/// `JSON.stringify` de los `.fsb`. Los stores de electron-store van con
/// espacios; la igualdad que vale es [`semantic_eq`], no los bytes.
pub(crate) fn write_json<T: Serialize>(value: &T) -> Result<Vec<u8>, ParseError> {
    serde_json::to_vec(value).map_err(|error| ParseError::Syntax {
        message: error.to_string(),
        line: None,
        column: None,
        path: None,
    })
}

pub(crate) fn prepare(bytes: &[u8]) -> Result<&[u8], ParseError> {
    let bytes = strip_bom(bytes);
    if starts_with_utf16_bom(bytes) {
        return Err(ParseError::encoding(
            "UTF-16 no se lee: FreeShow abre estos archivos como UTF-8",
        ));
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Err(ParseError::encoding("el archivo no es UTF-8"));
    };
    if text.chars().all(char::is_whitespace) {
        return Err(ParseError::empty());
    }
    Ok(bytes)
}

fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

fn starts_with_utf16_bom(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF])
}

fn map_json_error(error: serde_json::Error) -> ParseError {
    let message = error.to_string();
    if is_lone_surrogate(&message) {
        return ParseError::encoding(message);
    }
    let line = Some(error.line());
    let column = Some(error.column());
    match error.classify() {
        Category::Data => ParseError::Shape {
            message,
            line,
            column,
            path: None,
        },
        Category::Io | Category::Syntax | Category::Eof => ParseError::Syntax {
            message,
            line,
            column,
            path: None,
        },
    }
}

/// `\uD800` suelto. serde_json dice `lone leading surrogate` o, si el par no
/// llega a abrirse, `unexpected end of hex escape`. `\u12` es `invalid escape`
/// y sigue siendo sintaxis, no encoding.
pub(crate) fn is_lone_surrogate(message: &str) -> bool {
    message.contains("surrogate") || message.contains("unexpected end of hex escape")
}

#[cfg(test)]
mod tests {
    use super::{semantic_eq, value_tag};
    use serde_json::{Number, Value};

    #[test]
    fn semantic_eq_ignora_orden_y_grafia() {
        let left: Value = serde_json::from_str(r#"{"b":1,"a":1.50}"#).unwrap();
        let right: Value = serde_json::from_str(r#"{"a":1.5,"b":1.0}"#).unwrap();
        assert!(semantic_eq(&left, &right));
    }

    #[test]
    fn semantic_eq_enteros_distintos_no_se_redondean() {
        let grande = Value::Number(Number::from(9_007_199_254_740_993_u64));
        let redondeado = Value::Number(Number::from(9_007_199_254_740_992_u64));
        assert!(!semantic_eq(&grande, &redondeado));
    }

    #[test]
    fn semantic_eq_u64_contra_f64_convierte_los_dos() {
        let entero = Value::Number(Number::from(9_007_199_254_740_993_u64));
        let bits = 9_007_199_254_740_993_f64;
        let flotante = Value::Number(Number::from_f64(bits).unwrap());
        assert!(semantic_eq(&entero, &flotante));
        assert_eq!(bits, 9_007_199_254_740_992_f64);
    }

    #[test]
    fn semantic_eq_null_no_es_otro_tipo() {
        assert!(!semantic_eq(&Value::Null, &Value::Bool(false)));
        assert!(!semantic_eq(
            &Value::String(String::new()),
            &Value::Number(0.into())
        ));
    }

    #[test]
    fn value_tag_cubre_las_variantes() {
        assert_eq!(value_tag(&Value::Null), 0);
        assert_eq!(value_tag(&Value::Bool(true)), 1);
        assert_eq!(value_tag(&Value::from(1_u64)), 2);
        assert_eq!(value_tag(&Value::from("a")), 3);
        assert_eq!(value_tag(&Value::Array(vec![])), 4);
        assert_eq!(value_tag(&serde_json::json!({})), 5);
    }
}
