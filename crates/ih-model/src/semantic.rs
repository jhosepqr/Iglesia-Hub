//! Igualdad semántica del JSON. No es igualdad de bytes.

use serde_json::{Number, Value};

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
            // Tipos distintos. El tag exhaustivo obliga a mirar este brazo
            // si `Value` gana una variante.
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
