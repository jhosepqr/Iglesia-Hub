//! Tests de números de TESTING.md §1.2. Entran en `rust/1-model-show`.

use ih_model::{
    Item, Lenient, Presence, ShowFile, U64Field, parse_show, semantic_eq, utf16_len, write_show,
};
use serde_json::{Number, Value};

fn envelope(body: &str) -> Vec<u8> {
    format!(r#"["num-1",{body}]"#).into_bytes()
}

fn show_of(bytes: &[u8]) -> ShowFile {
    let original = bytes.to_vec();
    let file = parse_show(bytes).unwrap_or_else(|error| panic!("parse: {error}"));
    assert_eq!(
        bytes,
        original.as_slice(),
        "el parser no escribe ni muta el buffer"
    );
    file
}

fn timestamps_created(file: &ShowFile) -> &U64Field {
    file.show
        .timestamps
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()
        .created
        .as_ref()
        .unwrap()
}

fn first_pos(file: &ShowFile) -> &U64Field {
    file.show
        .slides
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()
        .values()
        .next()
        .unwrap()
        .as_valid()
        .unwrap()
        .items
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()[0]
        .as_valid()
        .unwrap()
        .lines
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()[0]
        .as_valid()
        .unwrap()
        .chords
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()[0]
        .as_valid()
        .unwrap()
        .pos
        .as_ref()
        .unwrap()
}

#[test]
fn f64_roundtrip_timestamps_and_pos() {
    let bytes = envelope(
        r#"{"timestamps":{"created":1700000000000,"modified":1700000000001,"used":null},"slides":{"s":{"items":[{"volume":1.5,"lines":[{"chords":[{"pos":4}]}]}]}}}"#,
    );
    let file = show_of(&bytes);
    let timestamps = file.show.timestamps.as_ref().unwrap().as_valid().unwrap();
    assert_eq!(
        timestamps.created.as_ref().unwrap().as_u64(),
        Some(1_700_000_000_000)
    );
    assert_eq!(
        timestamps.modified.as_ref().unwrap().as_u64(),
        Some(1_700_000_000_001)
    );
    assert_eq!(timestamps.used, Presence::Null);
    assert_eq!(first_pos(&file).as_u64(), Some(4));

    let item = file.show.slides.as_ref().unwrap().as_valid().unwrap()["s"]
        .as_valid()
        .unwrap()
        .items
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()[0]
        .as_valid()
        .unwrap();
    assert_eq!(item.volume, Presence::Value(Lenient::Valid(1.5)));

    let written = write_show(&file).unwrap();
    let text = String::from_utf8(written).unwrap();
    assert!(text.contains("\"created\":1700000000000"), "{text}");
    assert!(text.contains("\"modified\":1700000000001"), "{text}");
    assert!(text.contains("\"pos\":4"), "{text}");
    assert!(!text.contains("1700000000000.0"), "{text}");
    assert!(!text.contains("1700000000001.0"), "{text}");
    assert!(!text.contains("\"pos\":4.0"), "{text}");
    assert!(text.contains("\"used\":null"), "{text}");

    let again = show_of(text.as_bytes());
    let volume = again.show.slides.as_ref().unwrap().as_valid().unwrap()["s"]
        .as_valid()
        .unwrap()
        .items
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()[0]
        .as_valid()
        .unwrap()
        .volume
        .as_ref()
        .and_then(Lenient::as_f64)
        .unwrap();
    assert_eq!(volume.to_bits(), 1.5_f64.to_bits());
}

#[test]
fn f64_roundtrip_float_bits() {
    // `0.1` no es un entero. Sin `float_roundtrip` el parseo puede quedar a
    // 1 ULP aunque ryu, al escribir, elija la grafía corta del valor que haya
    // quedado. Se comparan bits, no la grafía.
    let bytes = envelope(r#"{"slides":{"s":{"items":[{"volume":0.1,"speed":2.5}]}}}"#);
    let file = show_of(&bytes);
    let item = file.show.slides.as_ref().unwrap().as_valid().unwrap()["s"]
        .as_valid()
        .unwrap()
        .items
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()[0]
        .as_valid()
        .unwrap();
    let volume = item.volume.as_ref().and_then(Lenient::as_f64).unwrap();
    let speed = item.speed.as_ref().and_then(Lenient::as_f64).unwrap();
    assert_eq!(volume.to_bits(), 0.1_f64.to_bits());
    assert_eq!(speed.to_bits(), 2.5_f64.to_bits());

    let written = write_show(&file).unwrap();
    let again = show_of(&written);
    let item = again.show.slides.as_ref().unwrap().as_valid().unwrap()["s"]
        .as_valid()
        .unwrap()
        .items
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()[0]
        .as_valid()
        .unwrap();
    assert_eq!(
        item.volume
            .as_ref()
            .and_then(Lenient::as_f64)
            .unwrap()
            .to_bits(),
        0.1_f64.to_bits()
    );
    assert_eq!(
        item.speed
            .as_ref()
            .and_then(Lenient::as_f64)
            .unwrap()
            .to_bits(),
        2.5_f64.to_bits()
    );
}

#[test]
fn u64_above_mantissa_stays_exact() {
    let big = 9_007_199_254_740_993_u64;
    let bytes = envelope(&format!(
        r#"{{"timestamps":{{"created":{big}}},"futureField":{big}}}"#
    ));
    let file = show_of(&bytes);
    assert_eq!(timestamps_created(&file).as_u64(), Some(big));
    let extra = file.show.extra.get("futureField").unwrap();
    assert_eq!(extra.as_u64(), Some(big));
    assert_ne!(extra.as_u64(), Some(9_007_199_254_740_992));

    let written = String::from_utf8(write_show(&file).unwrap()).unwrap();
    assert!(written.contains("9007199254740993"), "{written}");
    assert!(!written.contains("9007199254740992"), "{written}");
    assert!(!written.contains("9007199254740993.0"), "{written}");

    let as_u64 = Value::Number(Number::from(big));
    let as_f64 = Value::Number(Number::from_f64(big as f64).unwrap());
    assert_eq!(big as f64 as u64, 9_007_199_254_740_992);
    assert!(
        semantic_eq(&as_u64, &as_f64),
        "el cruce u64/f64 convierte los dos a f64"
    );
    let neighbor = Value::Number(Number::from(big - 1));
    assert!(
        !semantic_eq(&as_u64, &neighbor),
        "dos enteros distintos siguen siendo distintos"
    );
}

fn has_field_token(text: &str, field: &str, token: &str) -> bool {
    let needle = format!("\"{field}\":{token}");
    text.match_indices(&needle).any(|(at, _)| {
        matches!(
            text.as_bytes().get(at + needle.len()),
            Some(b',' | b'}' | b']')
        )
    })
}

fn number_token(token: &str) -> Value {
    serde_json::from_str(token).unwrap_or_else(|error| panic!("{token}: {error}"))
}

/// `1e309` no entra en `f64`. Sin `arbitrary_precision` el parse de un `Value`
/// falla. `cargo test --workspace` prende la feature por `ih-serde-regression`.
fn arbitrary_precision_leaked() -> bool {
    serde_json::from_str::<Value>("1e309").is_ok()
}

/// `1.5`, `-1`, `1e3`, `u64::MAX + 1` y `-0` no son `ParseError`. El token
/// queda en `Lenient<u64>::Raw` y se reescribe byte a byte. `semantic_eq`
/// compara por valor cuando `arbitrary_precision` está apagada.
#[test]
fn u64_tolerant_keeps_fraction_and_negative() {
    let bytes = envelope(
        r#"{"timestamps":{"created":1.5,"modified":-1,"used":1e3},"slides":{"s":{"settings":{"resolution":{"width":-0,"height":18446744073709551616}},"items":[{"lines":[{"chords":[{"pos":1.50}]}]}]}}}"#,
    );
    let file = show_of(&bytes);
    let timestamps = file.show.timestamps.as_ref().unwrap().as_valid().unwrap();
    assert_eq!(timestamps.created.as_ref().unwrap().raw_json(), Some("1.5"));
    assert_eq!(timestamps.modified.as_ref().unwrap().raw_json(), Some("-1"));
    assert_eq!(timestamps.used.as_ref().unwrap().raw_json(), Some("1e3"));
    let resolution = file.show.slides.as_ref().unwrap().as_valid().unwrap()["s"]
        .as_valid()
        .unwrap()
        .settings
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()
        .resolution
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap();
    assert_eq!(resolution.width.as_ref().unwrap().raw_json(), Some("-0"));
    assert_eq!(
        resolution.height.as_ref().unwrap().raw_json(),
        Some("18446744073709551616")
    );
    assert_eq!(first_pos(&file).raw_json(), Some("1.50"));
    assert!(timestamps_created(&file).as_u64().is_none());
    assert_ne!(timestamps.used.as_ref().unwrap().as_u64(), Some(1000));
    assert_ne!(resolution.width.as_ref().unwrap().as_u64(), Some(0));

    let text = String::from_utf8(write_show(&file).unwrap()).unwrap();
    for (field, token) in [
        ("created", "1.5"),
        ("modified", "-1"),
        ("used", "1e3"),
        ("width", "-0"),
        ("height", "18446744073709551616"),
        ("pos", "1.50"),
    ] {
        assert!(
            has_field_token(&text, field, token),
            "se perdió {field}={token} en {text}"
        );
    }
    assert!(!text.contains("\"used\":1000"), "{text}");
    assert!(!text.contains("\"width\":0"), "{text}");
    assert!(!text.contains("\"pos\":1.5}"), "{text}");
    assert!(!text.contains("\"pos\":1.5,"), "{text}");

    let again = show_of(text.as_bytes());
    let again_ts = again.show.timestamps.as_ref().unwrap().as_valid().unwrap();
    assert_eq!(again_ts.created.as_ref().unwrap().raw_json(), Some("1.5"));
    assert_eq!(again_ts.modified.as_ref().unwrap().raw_json(), Some("-1"));
    assert_eq!(again_ts.used.as_ref().unwrap().raw_json(), Some("1e3"));
    assert_eq!(first_pos(&again).raw_json(), Some("1.50"));
    let left = serde_json::to_value(&file).unwrap();
    let right = serde_json::to_value(&again).unwrap();
    assert!(semantic_eq(&left, &right));

    let max_token = u64::MAX.to_string();
    let max_file = show_of(&envelope(&format!(
        r#"{{"timestamps":{{"created":{max_token}}}}}"#
    )));
    assert_eq!(timestamps_created(&max_file).as_u64(), Some(u64::MAX));
    assert!(timestamps_created(&max_file).raw_json().is_none());
    let max_text = String::from_utf8(write_show(&max_file).unwrap()).unwrap();
    assert!(
        has_field_token(&max_text, "created", &max_token),
        "{max_text}"
    );
    assert!(!max_text.contains(&format!("{max_token}.0")), "{max_text}");

    assert!(semantic_eq(&number_token("1.5"), &number_token("1.50")));
    assert!(semantic_eq(&number_token("1"), &number_token("1.0")));
    assert!(semantic_eq(&number_token("-1"), &number_token("-1.0")));
    assert!(semantic_eq(&number_token("1e3"), &number_token("1000")));
    assert!(semantic_eq(
        &number_token("18446744073709551616"),
        &number_token("18446744073709552000")
    ));
    let above = 9_007_199_254_740_993_u64;
    assert!(semantic_eq(
        &Value::Number(Number::from(above)),
        &Value::Number(Number::from_f64(above as f64).unwrap())
    ));
    // `-0` == `0` y `u64::MAX` == el f64 de 2^64 valen en el build de
    // producto. Con `arbitrary_precision` unificada dejan de cumplirse.
    if !arbitrary_precision_leaked() {
        assert!(semantic_eq(&number_token("-0"), &number_token("0")));
        assert!(
            semantic_eq(
                &Value::Number(Number::from(u64::MAX)),
                &number_token("18446744073709551616")
            ),
            "u64::MAX y 2^64 caen en el mismo f64"
        );
    }
    assert!(!semantic_eq(
        &Value::Number(Number::from(above)),
        &Value::Number(Number::from(above - 1))
    ));
    assert!(!semantic_eq(&number_token("1.5"), &number_token("-1")));
    assert!(!semantic_eq(&number_token("1e3"), &number_token("-0")));
}

/// En `cargo test -p ih-model` la feature no llega. En
/// `cargo test --workspace` Cargo la unifica desde `ih-serde-regression`:
/// `1e309` parsea, `-0` deja de ser `semantic_eq` con `0`, y `u64::MAX`
/// deja de igualar el f64 `18446744073709551616`.
#[test]
#[ignore = "BUG: cargo test --workspace prende serde_json/arbitrary_precision en ih-model vía ih-serde-regression; -0 ya no es semantic_eq con 0 y u64::MAX ya no iguala su f64"]
fn workspace_build_keeps_arbitrary_precision_off() {
    assert!(
        !arbitrary_precision_leaked(),
        "1e309 parseó: arbitrary_precision está prendida"
    );
    assert!(semantic_eq(&number_token("-0"), &number_token("0")));
    assert!(semantic_eq(
        &Value::Number(Number::from(u64::MAX)),
        &number_token("18446744073709551616")
    ));
}

#[test]
fn typed_f64_beside_flatten_deserializes() {
    // El mismo JSON que `flatten_plus_arbitrary_precision_fails` rechaza cuando
    // la feature prohibida está prendida. Acá `ih-model` no la pide.
    let item: Item = serde_json::from_str(r#"{"volume":0.5,"other":1.25}"#).unwrap();
    assert_eq!(item.volume, Presence::Value(Lenient::Valid(0.5)));
    assert_eq!(item.extra.get("other").and_then(Value::as_f64), Some(1.25));
}

/// `34000e0040000` no es un `u64` canónico. `Lenient` lo guarda y `write_show`
/// lo reescribe. `serde_json::to_value` no puede armar el `Value`: el número
/// no entra en `f64`. No es un panic. `semantic_eq` no se puede calcular.
#[test]
fn raw_exponent_past_f64_roundtrips_bytes_but_not_value() {
    let bytes = br#"["id",{"timestamps":{"created":34000e0040000}}]"#;
    let file = show_of(bytes);
    assert_eq!(timestamps_created(&file).raw_json(), Some("34000e0040000"));
    let written = write_show(&file).unwrap();
    let text = String::from_utf8(written.clone()).unwrap();
    assert!(has_field_token(&text, "created", "34000e0040000"), "{text}");
    let again = show_of(&written);
    assert_eq!(timestamps_created(&again).raw_json(), Some("34000e0040000"));
    // Sin `arbitrary_precision` el número no entra en `Value`. Con la
    // feature unificada por el workspace, sí entra y `semantic_eq` corre.
    match serde_json::to_value(&file) {
        Err(error) => {
            assert!(
                !arbitrary_precision_leaked(),
                "to_value falló aunque arbitrary_precision está prendida: {error}"
            );
            assert!(error.to_string().contains("number out of range"), "{error}");
        }
        Ok(value) => {
            assert!(arbitrary_precision_leaked());
            let again_value = serde_json::to_value(&again).unwrap();
            assert!(semantic_eq(&value, &again_value));
        }
    }
}

/// El mismo token tendría que poder compararse. Hoy `to_value` falla y
/// `semantic_eq` no corre. FreeShow no lo escribe: en JS es Infinity y
/// `JSON.stringify` lo vuelve `null`.
#[test]
#[ignore = "BUG: un número que parse_show acepta como Raw (34000e0040000) hace fallar serde_json::to_value con number out of range, y semantic_eq no se puede calcular"]
fn raw_exponent_past_f64_can_be_compared() {
    let bytes = br#"["id",{"timestamps":{"created":34000e0040000}}]"#;
    let file = show_of(bytes);
    let written = write_show(&file).unwrap();
    let again = show_of(&written);
    let left = serde_json::to_value(&file).expect("to_value del original");
    let right = serde_json::to_value(&again).expect("to_value del roundtrip");
    assert!(semantic_eq(&left, &right));
}

#[test]
fn u64_string_is_kept_raw() {
    // FreeShow abre `created` aunque sea un string. El token vuelve igual.
    let bytes = envelope(r#"{"timestamps":{"created":"1700"}}"#);
    let file = show_of(&bytes);
    assert_eq!(timestamps_created(&file).raw_json(), Some("\"1700\""));
    let text = String::from_utf8(write_show(&file).unwrap()).unwrap();
    assert_eq!(text, r#"["num-1",{"timestamps":{"created":"1700"}}]"#);
}

#[test]
fn u64_bool_is_kept_raw() {
    let bytes = envelope(r#"{"timestamps":{"created":true}}"#);
    let file = show_of(&bytes);
    assert_eq!(timestamps_created(&file).raw_json(), Some("true"));
    assert_eq!(timestamps_created(&file).as_u64(), None);
    let text = String::from_utf8(write_show(&file).unwrap()).unwrap();
    assert_eq!(text, r#"["num-1",{"timestamps":{"created":true}}]"#);
}

#[test]
fn emoji_offset_is_utf16_not_chars() {
    let text = "Ñandú 🎶 canta";
    let mut prefix = String::new();
    for ch in text.chars() {
        prefix.push(ch);
        if ch == '🎶' {
            break;
        }
    }
    assert_eq!(utf16_len(&prefix), 8);
    assert_eq!(prefix.chars().count(), 7);
    assert_ne!(utf16_len(&prefix), prefix.chars().count());
}
