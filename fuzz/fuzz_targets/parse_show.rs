//! `parse_show` no paniquea con entrada arbitraria.
//! Si devuelve `Ok`, escribir y volver a leer tampoco: los dos valores
//! pasan `semantic_eq`. Un `ParseError` es una entrada inválida, no un crash.

#![no_main]

use ih_model::{parse_show, semantic_eq, write_show};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(file) = parse_show(data) else {
        return;
    };
    let written = match write_show(&file) {
        Ok(bytes) => bytes,
        Err(error) => panic!("write después de un parse Ok: {error}"),
    };
    let again = match parse_show(&written) {
        Ok(parsed) => parsed,
        Err(error) => panic!("reparse del write: {error}"),
    };
    let left = serde_json::to_value(&file).unwrap_or_else(|error| panic!("valor: {error}"));
    let right = serde_json::to_value(&again).unwrap_or_else(|error| panic!("valor: {error}"));
    assert!(
        semantic_eq(&left, &right),
        "semantic_eq falló en el roundtrip"
    );
});
