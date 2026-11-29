//! Un escalar con otro tipo JSON no tira el show. FreeShow lo abre igual.

use ih_model::{parse_show, semantic_eq, write_show};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|error| panic!("no pude leer {path}: {error}"))
}
use serde_json::Value;

fn assert_exact(input: &str) {
    let bytes = input.as_bytes();
    let owned = bytes.to_vec();
    let file = parse_show(bytes).unwrap_or_else(|error| panic!("parse: {error}"));
    assert_eq!(bytes, owned.as_slice());
    let written = write_show(&file).unwrap();
    assert_eq!(
        written,
        bytes,
        "se esperaba el mismo JSON\n{}",
        String::from_utf8_lossy(&written)
    );
    let original: Value = serde_json::from_slice(bytes).unwrap();
    let again: Value = serde_json::from_slice(&written).unwrap();
    assert!(semantic_eq(&original, &again));
}

#[test]
fn meta_ccli_and_year_as_numbers() {
    let input = r#"["id",{"meta":{"CCLI":12345,"year":2020}}]"#;
    assert_exact(input);
    let file = parse_show(input.as_bytes()).unwrap();
    let meta = file.show.meta.as_ref().unwrap().as_valid().unwrap();
    assert_eq!(meta.ccli.as_ref().unwrap().raw_json(), Some("12345"));
    assert_eq!(meta.year.as_ref().unwrap().raw_json(), Some("2020"));
    assert!(meta.ccli.as_ref().unwrap().as_str().is_none());
}

#[test]
fn notes_as_number() {
    let input = r#"["id",{"slides":{"s":{"notes":5}}}]"#;
    assert_exact(input);
    let file = parse_show(input.as_bytes()).unwrap();
    let notes = file.show.slides.as_ref().unwrap().as_valid().unwrap()["s"]
        .as_valid()
        .unwrap()
        .notes
        .as_ref()
        .unwrap();
    assert_eq!(notes.raw_json(), Some("5"));
}

#[test]
fn private_as_string() {
    let input = r#"["id",{"private":"true"}]"#;
    assert_exact(input);
    let file = parse_show(input.as_bytes()).unwrap();
    let private = file.show.private.as_ref().unwrap();
    assert_eq!(private.raw_json(), Some("\"true\""));
    assert!(private.as_bool().is_none());
}

#[test]
fn name_as_number() {
    let input = r#"["id",{"name":12}]"#;
    assert_exact(input);
    let file = parse_show(input.as_bytes()).unwrap();
    assert_eq!(file.show.name.as_ref().unwrap().raw_json(), Some("12"));
}

#[test]
fn timestamps_created_as_string() {
    let input = r#"["id",{"timestamps":{"created":"1700"}}]"#;
    assert_exact(input);
    let file = parse_show(input.as_bytes()).unwrap();
    let created = file
        .show
        .timestamps
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()
        .created
        .as_ref()
        .unwrap();
    assert_eq!(created.raw_json(), Some("\"1700\""));
    assert!(created.as_u64().is_none());
}

#[test]
fn show_loose_types_roundtrip_bytes() {
    let bytes = fixture("show-loose-types.show");
    let file = parse_show(&bytes).unwrap();
    let written = write_show(&file).unwrap();
    assert_eq!(written, bytes);
    let original: Value = serde_json::from_slice(&bytes).unwrap();
    let again: Value = serde_json::from_slice(&written).unwrap();
    assert!(semantic_eq(&original, &again));
    assert_eq!(
        file.show.private.as_ref().unwrap().raw_json(),
        Some("\"true\"")
    );
    assert_eq!(file.show.name.as_ref().unwrap().raw_json(), Some("12"));
    let meta = file.show.meta.as_ref().unwrap().as_valid().unwrap();
    assert_eq!(meta.ccli.as_ref().unwrap().raw_json(), Some("12345"));
    assert_eq!(meta.year.as_ref().unwrap().raw_json(), Some("2020"));
    assert_eq!(
        file.show
            .timestamps
            .as_ref()
            .unwrap()
            .as_valid()
            .unwrap()
            .created
            .as_ref()
            .unwrap()
            .raw_json(),
        Some("\"1700\"")
    );
    assert_eq!(
        file.show.slides.as_ref().unwrap().as_valid().unwrap()["s"]
            .as_valid()
            .unwrap()
            .notes
            .as_ref()
            .unwrap()
            .raw_json(),
        Some("5")
    );
}
