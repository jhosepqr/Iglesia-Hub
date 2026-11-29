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

fn numbers_eq(left: &Number, right: &Number) -> bool {
    if !left.is_f64() && !right.is_f64() {
        return left.as_u64() == right.as_u64() && left.as_i64() == right.as_i64();
    }
    match (left.as_f64(), right.as_f64()) {
        (Some(left), Some(right)) => left == right,
        (None, _) | (_, None) => false,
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
