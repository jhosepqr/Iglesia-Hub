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
    // Un `Raw` con un número que no entra en `Value` (`34000e0040000`) hace
    // fallar `to_value` sin paniquear el parser. Los dos lados tienen que
    // coincidir. El caso está en `raw_exponent_past_f64_roundtrips_bytes`.
    match (serde_json::to_value(&file), serde_json::to_value(&again)) {
        (Ok(left), Ok(right)) => {
            assert!(
                semantic_eq(&left, &right),
                "semantic_eq falló en el roundtrip"
            );
        }
        (Err(_), Err(_)) => {}
        (Ok(_), Err(error)) | (Err(error), Ok(_)) => {
            panic!("to_value asimétrico después del roundtrip: {error}");
        }
    }
});
