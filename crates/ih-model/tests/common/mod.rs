use ih_model::{ShowFile, parse_show, semantic_eq, write_show};
use serde_json::Value;

pub fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|error| panic!("no pude leer {path}: {error}"))
}

pub fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)
}

/// Parsea, reescribe y compara los dos JSON con `semantic_eq`.
pub fn round_trip(bytes: &[u8]) -> (ShowFile, String) {
    let before = bytes.to_vec();
    let file = parse_show(bytes).unwrap_or_else(|error| panic!("parse: {error}"));
    assert_eq!(
        bytes,
        before.as_slice(),
        "el parser no tiene que tocar el buffer"
    );
    let written = write_show(&file).unwrap_or_else(|error| panic!("write: {error}"));
    let text = String::from_utf8(written.clone()).unwrap_or_else(|error| panic!("utf-8: {error}"));
    let original: Value = serde_json::from_slice(strip_bom(bytes))
        .unwrap_or_else(|error| panic!("json original: {error}"));
    let again: Value =
        serde_json::from_slice(&written).unwrap_or_else(|error| panic!("json escrito: {error}"));
    assert!(
        semantic_eq(&original, &again),
        "el round-trip cambió el valor\n{text}"
    );
    let file_again = parse_show(&written).unwrap_or_else(|error| panic!("reparse: {error}"));
    let second = write_show(&file_again).unwrap();
    let second_value: Value = serde_json::from_slice(&second).unwrap();
    assert!(semantic_eq(&again, &second_value));
    (file, text)
}
