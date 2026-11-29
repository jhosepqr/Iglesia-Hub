//! Grafía de guardado contra `JSON.stringify` (Node 22).
//!
//! Cada token se prueba en un `f64` tipado (`volume`), en `extra` y en un
//! campo `Value` (`fromTime`). El resultado esperado está fijo: es lo que
//! Node escribe, no los bytes de entrada. `34000e0040000` es la excepción:
//! no entra en `f64`, el subárbol queda en crudo y sale byte a byte.

use ih_model::{DiagnosticKind, JsonValue, parse_show, write_show};

fn saved(input: &str) -> String {
    let bytes = input.as_bytes();
    let owned = bytes.to_vec();
    let file = parse_show(bytes).unwrap_or_else(|error| panic!("parse: {error}"));
    assert_eq!(bytes, owned.as_slice(), "el parser no muta el buffer");
    String::from_utf8(write_show(&file).unwrap()).unwrap()
}

/// `JSON.stringify` de cada token, medido en Node 22.
const CASES: &[(&str, &str)] = &[
    ("1", "1"),
    ("2", "2"),
    ("0", "0"),
    ("0.5", "0.5"),
    ("-0", "0"),
    ("1e3", "1000"),
    ("1000", "1000"),
    ("1e21", "1e+21"),
    ("5e-7", "5e-7"),
    ("0.30000000000000004", "0.30000000000000004"),
    ("18446744073709552000", "18446744073709552000"),
];

#[test]
fn saved_numbers_match_json_stringify_in_f64_extra_and_value() {
    for (input, expected) in CASES {
        let volume = format!(r#"["id",{{"slides":{{"s":{{"items":[{{"volume":{input}}}]}}}}}}]"#);
        let volume_expected =
            format!(r#"["id",{{"slides":{{"s":{{"items":[{{"volume":{expected}}}]}}}}}}]"#);
        assert_eq!(saved(&volume), volume_expected, "f64 {input}");

        let extra = format!(r#"["id",{{"zz":{input}}}]"#);
        let extra_expected = format!(r#"["id",{{"zz":{expected}}}]"#);
        assert_eq!(saved(&extra), extra_expected, "extra {input}");

        let value = format!(r#"["id",{{"slides":{{"s":{{"items":[{{"fromTime":{input}}}]}}}}}}]"#);
        let value_expected =
            format!(r#"["id",{{"slides":{{"s":{{"items":[{{"fromTime":{expected}}}]}}}}}}]"#);
        assert_eq!(saved(&value), value_expected, "value {input}");
    }
}

/// Bytes guardados, no el valor parseado. El token esperado es `to_string()`
/// del entero: 2^53+1, 2^60, `u64::MAX` e `i64::MIN`.
#[test]
fn saved_integer_bytes_stay_exact_in_extra_value_and_timestamps() {
    let tokens = [
        ((1_u64 << 53) + 1).to_string(),
        (1_u64 << 60).to_string(),
        u64::MAX.to_string(),
        i64::MIN.to_string(),
    ];
    for token in &tokens {
        let extra = format!(r#"["id",{{"zz":{token}}}]"#);
        assert_eq!(saved(&extra), extra, "extra {token}");

        let value = format!(r#"["id",{{"slides":{{"s":{{"items":[{{"fromTime":{token}}}]}}}}}}]"#);
        let value_expected =
            format!(r#"["id",{{"slides":{{"s":{{"items":[{{"fromTime":{token}}}]}}}}}}]"#);
        assert_eq!(saved(&value), value_expected, "value {token}");

        let timestamps = format!(r#"["id",{{"timestamps":{{"created":{token}}}}}]"#);
        assert_eq!(saved(&timestamps), timestamps, "timestamps {token}");
    }
}

#[test]
fn json_value_get_missing_key_is_none() {
    let nested = parse_show(br#"["id",{"zz":{"a":1,"b":{"c":2}}}]"#).unwrap();
    let zz = nested.show.extra.get("zz").unwrap();
    assert_eq!(zz.get("a").and_then(JsonValue::as_i64), Some(1));
    assert_eq!(
        zz.get("b")
            .and_then(|value| value.get("c"))
            .and_then(JsonValue::as_i64),
        Some(2)
    );
    assert!(zz.get("no-esta").is_none());

    let scalar = parse_show(br#"["id",{"zz":1}]"#).unwrap();
    assert!(scalar.show.extra.get("zz").unwrap().get("a").is_none());

    let split = parse_show(br#"["id",{"zz":{"a":1,"b":34000e0040000}}]"#).unwrap();
    let zz = split.show.extra.get("zz").unwrap();
    assert_eq!(zz.get("a").and_then(JsonValue::as_i64), Some(1));
    assert!(matches!(zz.get("b"), Some(JsonValue::Raw(_))));
    assert!(zz.get("no-esta").is_none());
}

#[test]
fn volume_speed_and_extra_roundtrip_like_json_stringify() {
    let input = r#"["song",{"name":"Noche","slides":{"s":{"items":[{"volume":1,"speed":2,"fromTime":1e3}]}},"zz":-0}]"#;
    let expected = r#"["song",{"name":"Noche","slides":{"s":{"items":[{"volume":1,"speed":2,"fromTime":1000}]}},"zz":0}]"#;
    assert_eq!(saved(input), expected);
}

#[test]
fn out_of_range_number_opens_and_keeps_its_token() {
    let cases = [
        (
            r#"["id",{"zz":34000e0040000}]"#,
            &[("zz", DiagnosticKind::NumberOutOfRange)][..],
        ),
        (
            r#"["id",{"slides":{"s":{"future":34000e0040000}}}]"#,
            &[("slides.s.future", DiagnosticKind::NumberOutOfRange)][..],
        ),
        (
            r#"["id",{"quickAccess":{"n":34000e0040000}}]"#,
            &[("quickAccess.n", DiagnosticKind::NumberOutOfRange)][..],
        ),
        (
            r#"["id",{"timestamps":{"created":34000e0040000},"zz":34000e0040000,"n":1e3}]"#,
            &[
                ("timestamps.created", DiagnosticKind::RawFallback),
                ("zz", DiagnosticKind::NumberOutOfRange),
            ][..],
        ),
    ];
    for (input, expected) in cases {
        let file = parse_show(input.as_bytes()).unwrap_or_else(|error| panic!("{input}: {error}"));
        let got: Vec<_> = file
            .diagnostics()
            .into_iter()
            .map(|diagnostic| (diagnostic.path, diagnostic.kind))
            .collect();
        let expected: Vec<_> = expected
            .iter()
            .map(|(path, kind)| ((*path).to_owned(), *kind))
            .collect();
        assert_eq!(got, expected, "{input}");
        let written = String::from_utf8(write_show(&file).unwrap()).unwrap();
        if input.contains("1e3") {
            let expected_text = input.replace("1e3", "1000");
            assert_eq!(written, expected_text, "{input}");
        } else {
            assert_eq!(written, input, "{input}");
        }
    }
}
