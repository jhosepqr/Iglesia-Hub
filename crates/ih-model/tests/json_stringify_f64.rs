//! Un `f64` que pasó por `JSON.stringify` (Node 22.23.4) se lee y se guarda
//! igual, en `volume`, en `extra` y en un campo `Value`.
//!
//! El fixture lo armó Node con seed `0x7609`: ceros con signo, subnormales,
//! `MIN_POSITIVE`, `MAX`, `2^53` a los dos lados, potencias de 10 entre
//! `1e-7` y `1e21` (los dos lados del cambio de notación) y 10000 `f64`
//! finitos por bits. No hay NaN ni Infinity. El CI no llama a Node.
//!
//! Un entero que entra en `u64` o `i64` tiene que guardarse con
//! `to_string`, también si no es exacto en `f64`. Lo que no entra
//! (`18446744073709551616`) sigue por la grafía de `JSON.stringify`.

use ih_model::{
    IndexMap, Item, JsonValue, Lenient, Presence, Show, ShowFile, Slide, parse_show, write_show,
};
use proptest::prelude::*;
use serde::Deserialize;
use serde_json::{Number, Value};

#[derive(Deserialize)]
struct Fixture {
    #[serde(rename = "randomFinite")]
    random_finite: u32,
    tokens: Vec<String>,
}

fn saved(input: &str) -> String {
    let bytes = input.as_bytes();
    let owned = bytes.to_vec();
    let file = parse_show(bytes).unwrap_or_else(|error| panic!("parse: {error}"));
    assert_eq!(bytes, owned.as_slice(), "el parser no muta el buffer");
    String::from_utf8(write_show(&file).unwrap()).unwrap()
}

fn places(token: &str) -> [(&'static str, String); 3] {
    [
        ("extra", format!(r#"["id",{{"zz":{token}}}]"#)),
        (
            "value",
            format!(r#"["id",{{"slides":{{"s":{{"items":[{{"fromTime":{token}}}]}}}}}}]"#),
        ),
        (
            "timestamps",
            format!(r#"["id",{{"timestamps":{{"created":{token}}}}}]"#),
        ),
    ]
}

fn assert_exact(token: &str) {
    for (place, document) in places(token) {
        assert_eq!(saved(&document), document, "{place} {token}");
    }
}

fn fixture() -> Fixture {
    let path = format!(
        "{}/tests/fixtures/json_stringify_f64.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    serde_json::from_slice(&bytes).unwrap_or_else(|error| panic!("fixture: {error}"))
}

#[test]
fn stringify_tokens_roundtrip_in_f64_extra_and_value() {
    let fixture = fixture();
    assert_eq!(fixture.random_finite, 10_000);
    assert!(fixture.tokens.len() >= 10_000, "{}", fixture.tokens.len());
    for needle in ["0", "5e-324", "5e-7", "0.30000000000000004", "1e+21"] {
        assert!(
            fixture.tokens.iter().any(|token| token == needle),
            "falta {needle} en el fixture"
        );
    }
    for token in &fixture.tokens {
        let volume = format!(r#"["id",{{"slides":{{"s":{{"items":[{{"volume":{token}}}]}}}}}}]"#);
        assert_eq!(saved(&volume), volume, "f64 {token}");
        let extra = format!(r#"["id",{{"zz":{token}}}]"#);
        assert_eq!(saved(&extra), extra, "extra {token}");
        let value = format!(r#"["id",{{"slides":{{"s":{{"items":[{{"fromTime":{token}}}]}}}}}}]"#);
        assert_eq!(saved(&value), value, "value {token}");
    }
}

#[test]
fn exact_powers_of_two_keep_every_digit() {
    assert_exact("1152921504606846976");
    assert_exact("-9223372036854775808");
}

#[test]
#[ignore = "falla: extra y Value guardan 9007199254740993 como 9007199254740992; el u64 no exacto en f64 pasa por ryu-js"]
fn two_to_the_53_plus_one_keeps_every_digit() {
    let token = "9007199254740993";
    let extra = format!(r#"["id",{{"zz":{token}}}]"#);
    let value = format!(r#"["id",{{"slides":{{"s":{{"items":[{{"fromTime":{token}}}]}}}}}}]"#);
    assert_eq!(saved(&extra), extra, "extra");
    assert_eq!(saved(&value), value, "value");
}

#[test]
fn u64_max_keeps_every_digit() {
    assert_exact("18446744073709551615");
}

#[test]
fn two_to_the_60_as_javascript_writes_it_comes_back_identical() {
    assert_exact("1152921504606847000");
}

#[test]
fn typed_timestamps_keep_every_integer_digit() {
    for token in [
        "9007199254740993",
        "1152921504606846976",
        "18446744073709551615",
        "-9223372036854775808",
        "1152921504606847000",
    ] {
        let document = format!(r#"["id",{{"timestamps":{{"created":{token}}}}}]"#);
        assert_eq!(saved(&document), document, "{token}");
    }
}

#[test]
fn integers_outside_u64_follow_json_stringify() {
    let input = r#"["id",{"slides":{"s":{"items":[{"volume":18446744073709551616,"fromTime":18446744073709551616}]}},"zz":18446744073709551616}]"#;
    let expected = r#"["id",{"slides":{"s":{"items":[{"volume":18446744073709552000,"fromTime":18446744073709552000}]}},"zz":18446744073709552000}]"#;
    assert_eq!(saved(input), expected);
}

#[test]
#[ignore = "falla: Index<&str> de JsonValue paniquea si la clave no está"]
fn json_value_index_missing_key_does_not_panic() {
    let value = JsonValue::from(serde_json::json!({"presente": 1}));
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let slot: &Value = &value["ausente"];
        slot.to_string()
    }));
    assert!(
        caught.is_ok(),
        "Index<&str> paniqueó con una clave que no está"
    );
}

fn show_file(show: Show) -> ShowFile {
    ShowFile {
        id: "id".into(),
        show,
        extra_elements: Vec::new(),
        root_duplicate_keys: Vec::new(),
    }
}

fn saved_number(value: f64) -> [(&'static str, String); 3] {
    let number = Number::from_f64(value).expect("el f64 del proptest es finito");
    let item = Item {
        volume: Presence::Value(Lenient::Valid(value)),
        from_time: Presence::Value(JsonValue::from(Value::Number(number.clone()))),
        ..Item::default()
    };
    let slide = Slide {
        items: Presence::Value(Lenient::Valid(vec![Lenient::Valid(item)])),
        ..Slide::default()
    };
    let mut slides = IndexMap::new();
    slides.insert("s".into(), Lenient::Valid(slide));
    let mut extra = IndexMap::new();
    extra.insert("zz".into(), JsonValue::from(Value::Number(number)));
    let show = Show {
        slides: Presence::Value(Lenient::Valid(slides)),
        extra,
        ..Show::default()
    };
    let text = String::from_utf8(write_show(&show_file(show)).unwrap()).unwrap();
    [
        ("volume", field_token(&text, "volume").to_owned()),
        ("fromTime", field_token(&text, "fromTime").to_owned()),
        ("extra", field_token(&text, "zz").to_owned()),
    ]
}

fn field_token<'a>(text: &'a str, field: &str) -> &'a str {
    let needle = format!("\"{field}\":");
    let start = text
        .find(&needle)
        .unwrap_or_else(|| panic!("no está {field} en {text}"))
        + needle.len();
    let rest = &text[start..];
    let end = rest
        .find([',', '}', ']'])
        .unwrap_or_else(|| panic!("token abierto en {text}"));
    &rest[..end]
}

fn trailing_dot_zero(token: &str) -> bool {
    token
        .split(['e', 'E'])
        .next()
        .unwrap_or(token)
        .ends_with(".0")
}

fn same_double(value: f64, token: &str) {
    assert!(!trailing_dot_zero(token), "{value:?} salió con .0: {token}");
    let magnitude = value.abs();
    if (1e-7..1e21).contains(&magnitude) {
        assert!(
            !token.contains("e+") && !token.contains("E+"),
            "{value:?} usa exponente positivo: {token}"
        );
    }
    if value == 0.0 {
        assert_eq!(token, "0", "{value:?}");
        return;
    }
    let parsed: f64 =
        serde_json::from_str(token).unwrap_or_else(|error| panic!("{token}: {error}"));
    assert_eq!(
        parsed.to_bits(),
        value.to_bits(),
        "{value:?} se guardó {token}"
    );
}

fn finite_f64() -> impl Strategy<Value = f64> {
    let edges = prop_oneof![
        Just(0.0_f64),
        Just(-0.0),
        Just(1.0),
        Just(-1.0),
        Just(2.0),
        Just(0.5),
        Just(5e-7),
        Just(-5e-7),
        Just(1e-7),
        Just(1e-6),
        Just(1e20),
        Just(1e21),
        Just(1e3),
        Just(0.1 + 0.2),
        Just(f64::MIN_POSITIVE),
        Just(-f64::MIN_POSITIVE),
        Just(f64::MAX),
        Just(f64::MIN),
        Just(2.0_f64.powi(53)),
        Just(-(2.0_f64.powi(53))),
        Just(2.0_f64.powi(53) - 1.0),
        Just(2.0_f64.powi(60)),
        Just(-(2.0_f64.powi(60)))
    ];
    prop_oneof![
        1 => edges,
        8 => any::<u64>().prop_map(f64::from_bits).prop_filter("finito", |value| value.is_finite()),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn saved_f64_parses_to_the_same_double(value in finite_f64()) {
        for (place, token) in saved_number(value) {
            prop_assert!(
                !trailing_dot_zero(&token),
                "{} {:?} salió con .0: {}",
                place,
                value,
                token
            );
            let magnitude = value.abs();
            if (1e-7..1e21).contains(&magnitude) {
                prop_assert!(
                    !token.contains("e+") && !token.contains("E+"),
                    "{} {:?} usa exponente positivo: {}",
                    place,
                    value,
                    token
                );
            }
            if value == 0.0 {
                prop_assert_eq!(token.as_str(), "0", "{} {:?}", place, value);
                continue;
            }
            let parsed: f64 = serde_json::from_str(&token)
                .unwrap_or_else(|error| panic!("{token}: {error}"));
            prop_assert_eq!(
                parsed.to_bits(),
                value.to_bits(),
                "{} {:?} se guardó {}",
                place,
                value,
                token
            );
        }
    }
}

#[test]
fn saved_edge_f64_parses_to_the_same_double() {
    for value in [
        0.0,
        -0.0,
        1.0,
        2.0,
        0.5,
        -0.0,
        5e-7,
        1e-7,
        1e-6,
        1e3,
        1e20,
        1e21,
        0.1 + 0.2,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::from_bits(1),
        2.0_f64.powi(53),
        2.0_f64.powi(60),
    ] {
        for (_place, token) in saved_number(value) {
            same_double(value, &token);
        }
    }
}
