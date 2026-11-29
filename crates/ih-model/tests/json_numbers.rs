//! Grafía de guardado contra `JSON.stringify` (Node 22).
//!
//! Cada token se prueba en un `f64` tipado (`volume`), en `extra` y en un
//! campo `Value` (`fromTime`). El resultado esperado está fijo: es lo que
//! Node escribe, no los bytes de entrada. `34000e0040000` es la excepción:
//! no entra en `f64`, el subárbol queda en crudo y sale byte a byte.

use ih_model::{DiagnosticKind, parse_show, write_show};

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
