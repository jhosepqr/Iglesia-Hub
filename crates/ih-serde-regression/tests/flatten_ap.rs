//! `flatten` + `arbitrary_precision` sigue fallando en el caso que bufferiza
//! el número (serde-rs/json#1157). El mismo JSON, leído con el modelo de
//! producto, entra.

use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct NumericFlatten {
    volume: f64,
    #[serde(flatten)]
    extra: HashMap<String, f64>,
}

#[test]
fn flatten_plus_arbitrary_precision_fails() {
    let json = r#"{"volume":0.5,"other":1.25}"#;
    let error = serde_json::from_str::<NumericFlatten>(json)
        .expect_err("con arbitrary_precision el flatten de f64 tiene que fallar");
    let message = error.to_string();
    assert!(
        message.contains("invalid type: map"),
        "el mensaje tiene que nombrar el mapa privado del número, fue: {message}"
    );

    // El mismo JSON contra `Item` (`volume` tipado, `extra` aplanado a
    // `Map<String, Value>`). En este binario la feature está unificada
    // porque el test depende de `ih-model` y de `serde_json` con
    // `arbitrary_precision`. Ese struct igual deserializa en serde_json
    // 1.0.154. El grafo de producto, sin la feature, es
    // `cargo tree -p ih-model -e features -i serde_json`
    // y el test `typed_f64_beside_flatten_deserializes` de `ih-model`.
    let item: ih_model::Item = serde_json::from_str(json).expect("Item deserializa el mismo JSON");
    assert_eq!(
        item.volume,
        ih_model::Presence::Value(ih_model::Lenient::Valid(0.5))
    );
    assert!(item.extra.contains_key("other"));
}
