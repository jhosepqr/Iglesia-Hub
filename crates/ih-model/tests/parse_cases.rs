//! Resto de §1.2 y de la tabla de parseo de ARCHITECTURE §11.

mod common;

use common::{fixture, round_trip};
use ih_model::{
    CompatShow, CompatWarning, JsonValue, Lenient, ParseError, Presence, Show, ShowFile, parse_fsb,
    parse_show, parse_show_compat, semantic_eq, utf16_len, write_show,
};
use serde_json::Value;

#[test]
fn empty_file_is_empty_error() {
    for bytes in [
        b"".as_slice(),
        b"   \n\t",
        b"\n",
        b"\xEF\xBB\xBF",
        b"\xEF\xBB\xBF  \r\n",
    ] {
        let error = parse_show(bytes).unwrap_err();
        assert!(
            matches!(error, ParseError::Empty { path: None }),
            "{error:?} {bytes:?}"
        );
    }
}

#[test]
fn utf16_is_encoding() {
    let le = [0xFF, 0xFE, b'{', 0x00, b'}', 0x00];
    let be = [0xFE, 0xFF, 0x00, b'{'];
    let invalid = [0xFF, 0x00, 0x00];
    for bytes in [&le[..], &be[..], &invalid[..]] {
        let error = parse_show(bytes).unwrap_err();
        assert!(matches!(error, ParseError::Encoding { .. }), "{error:?}");
    }
}

#[test]
fn lone_surrogate_is_encoding_and_a_pair_is_text() {
    let leading = br#"["id",{"name":"\uD800"}]"#;
    let trailing = br#"["id",{"name":"\uDC00"}]"#;
    for bytes in [leading, trailing] {
        let error = parse_show(bytes).unwrap_err();
        assert!(matches!(error, ParseError::Encoding { .. }), "{error:?}");
    }
    let pair = br#"["id",{"name":"\uD800\uDC00"}]"#;
    let file = parse_show(pair).unwrap();
    assert_eq!(
        file.show.name.as_ref().and_then(Lenient::as_str),
        Some("\u{10000}")
    );

    let invalid_hex = br#"["id",{"name":"\u12"}]"#;
    let error = parse_show(invalid_hex).unwrap_err();
    assert!(matches!(error, ParseError::Syntax { .. }), "{error:?}");
}

#[test]
fn number_out_of_range_stays_syntax() {
    // `1e400` no se lee como Infinity. Queda en BUGS.md.
    let error = parse_show(br#"["id",{"slides":{"s":{"items":[{"volume":1e400}]}}}]"#).unwrap_err();
    assert!(matches!(error, ParseError::Syntax { .. }), "{error:?}");
}

#[test]
fn nan_and_infinity_are_syntax() {
    for bytes in [
        br#"["id",{"name":NaN}]"#.as_slice(),
        br#"["id",{"name":Infinity}]"#,
        br#"["id",{"name":-Infinity}]"#,
    ] {
        let error = parse_show(bytes).unwrap_err();
        assert!(matches!(error, ParseError::Syntax { .. }), "{error:?}");
    }
}

#[test]
fn strict_json_does_not_cut() {
    let bytes = br#"["id",{"name":"x"}]BASURA"#;
    let owned = bytes.to_vec();
    let error = parse_show(bytes).unwrap_err();
    assert!(matches!(error, ParseError::Syntax { .. }), "{error:?}");
    assert_eq!(bytes, owned.as_slice());
}

#[test]
fn strict_vs_compat() {
    let truncated = fixture("show-truncated.show");
    let owned = truncated.clone();
    let strict = parse_show(&truncated).unwrap_err();
    assert!(matches!(strict, ParseError::Syntax { .. }), "{strict:?}");
    assert_eq!(
        truncated, owned,
        "ni el estricto ni el compat escriben el archivo"
    );

    let recovered = parse_show_compat(&truncated).unwrap();
    let CompatShow::Recovered { file, warning } = recovered else {
        panic!("el corte en }}\"] tenía que rescatar, fue {recovered:?}");
    };
    assert_eq!(warning, CompatWarning::Truncated);
    assert_eq!(file.id, "trunc-1");
    assert_eq!(
        file.show.name.as_ref().and_then(Lenient::as_str),
        Some("cortado")
    );

    let cut_at = truncated
        .windows(3)
        .position(|window| window == b"}}]")
        .unwrap();
    let prefix = &truncated[..cut_at + 3];
    let prefix_value: Value = serde_json::from_slice(prefix).unwrap();
    let recovered_value = serde_json::to_value(&file).unwrap();
    assert!(semantic_eq(&prefix_value, &recovered_value));

    let mid = br#"["id",{"name":"a mitad"#;
    let mid_owned = *mid;
    assert!(matches!(parse_show(mid), Err(ParseError::Syntax { .. })));
    assert!(matches!(
        parse_show_compat(mid),
        Err(ParseError::Syntax { .. })
    ));
    assert_eq!(mid, &mid_owned);

    let exact = parse_show_compat(br#"["id",{"name":"ok"}]"#).unwrap();
    assert!(matches!(exact, CompatShow::Exact(_)));
}

#[test]
fn bom_stripped() {
    let bytes = fixture("show-bom.show");
    assert_eq!(&bytes[..3], b"\xEF\xBB\xBF");
    let (file, text) = round_trip(&bytes);
    assert!(!text.as_bytes().starts_with(b"\xEF\xBB\xBF"));
    assert_eq!(file.id, "bom-1");
    let without = parse_show(&bytes[3..]).unwrap();
    assert_eq!(file, without);
}

#[test]
fn show_object_rejected() {
    let object = fixture("show-not-tuple.json");
    let error = parse_show(&object).unwrap_err();
    assert!(matches!(error, ParseError::NotTuple { .. }), "{error:?}");
    assert!(matches!(
        parse_show(br"null"),
        Err(ParseError::NotTuple { .. })
    ));
    assert!(matches!(
        parse_show(br"[]"),
        Err(ParseError::NotTuple { .. })
    ));
    assert!(matches!(
        parse_show(br#"["solo-id"]"#),
        Err(ParseError::NotTuple { .. })
    ));
    assert!(matches!(
        parse_show(br#"[1,{"name":"x"}]"#),
        Err(ParseError::NotTuple { .. })
    ));

    let fsb = parse_fsb(br#"{"name":"Biblia de prueba","books":[]}"#).unwrap();
    assert!(fsb.id.is_none());
    assert_eq!(fsb.body["name"], "Biblia de prueba");
    let tuple = parse_fsb(br#"["bib-1",{"name":"Biblia de prueba"}]"#).unwrap();
    assert_eq!(tuple.id.as_deref(), Some("bib-1"));
    assert_eq!(tuple.body["name"], "Biblia de prueba");
}

#[test]
fn tuple_extra_elements() {
    let bytes = br#"["id-1",{"name":"con cola"},{"keep":true},"nota"]"#;
    let (file, _) = round_trip(bytes);
    assert_eq!(file.extra_elements.len(), 2);
    assert_eq!(
        file.extra_elements[0]
            .get("keep")
            .and_then(|value| value.as_bool()),
        Some(true)
    );
    assert_eq!(file.extra_elements[1], "nota");
}

#[test]
fn null_is_not_absent() {
    let with_null = br#"["id",{"category":null,"futureNull":null}]"#;
    let (file, text) = round_trip(with_null);
    assert_eq!(file.show.category, Presence::Null);
    assert_eq!(
        file.show.extra.get("futureNull").cloned(),
        Some(JsonValue::from(Value::Null))
    );
    assert!(text.contains("\"category\":null"), "{text}");
    assert!(text.contains("\"futureNull\":null"), "{text}");

    let absent = br#"["id",{"name":"sin categoria"}]"#;
    let (file, text) = round_trip(absent);
    assert_eq!(file.show.category, Presence::Absent);
    assert!(!file.show.extra.contains_key("futureNull"));
    let show = serde_json::from_str::<Value>(&text).unwrap();
    let show = show.get(1).unwrap().as_object().unwrap();
    assert!(!show.contains_key("category"));
    assert!(!show.contains_key("futureNull"));
    assert!(semantic_eq(&Value::Null, &Value::Null));
    assert!(!semantic_eq(
        &serde_json::json!({"category": null}),
        &serde_json::json!({})
    ));
}

#[test]
fn preserve_order_value_rewrite() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/rust-migration/golden-examples/serde/roundtrip-input.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    let written = serde_json::to_string(&value).unwrap();
    let again: Value = serde_json::from_str(&written).unwrap();
    let keys: Vec<_> = again.as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys.first().map(String::as_str), Some("b"));
    assert_eq!(keys.get(1).map(String::as_str), Some("a"));
    assert!(written.find("\"b\"").unwrap() < written.find("\"a\"").unwrap());
    assert_eq!(
        again.get("big").and_then(Value::as_u64),
        Some(9_007_199_254_740_993)
    );
}

#[test]
fn deny_unknown_fields_is_absent() {
    let root = format!("{}/src", env!("CARGO_MANIFEST_DIR"));
    let mut pending = vec![std::path::PathBuf::from(root)];
    let mut saw_rs = false;
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            if path.extension().is_some_and(|ext| ext == "rs") {
                saw_rs = true;
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(
                    !text.contains("deny_unknown_fields"),
                    "{} no puede rechazar claves desconocidas",
                    path.display()
                );
            }
        }
    }
    assert!(saw_rs);
}

#[test]
fn crlf_is_accepted() {
    let bytes = b"[\r\n\"id\",\r\n{\"name\":\"con crlf\",\"notes\":\"linea\"}\r\n]";
    let (file, _) = round_trip(bytes);
    assert_eq!(
        file.show.name.as_ref().and_then(Lenient::as_str),
        Some("con crlf")
    );
}

#[test]
fn rtl_text_has_no_direction_marks() {
    let bytes = "[\"id\",{\"slides\":{\"s\":{\"notes\":\"שלום\",\"items\":[{\"lines\":[{\"text\":[{\"value\":\"שלום עליך\"}]}]}]}}}]";
    let (file, text) = round_trip(bytes.as_bytes());
    let notes = file.show.slides.as_ref().unwrap().as_valid().unwrap()["s"]
        .as_valid()
        .unwrap()
        .notes
        .as_ref()
        .and_then(Lenient::as_str)
        .unwrap();
    assert_eq!(notes, "שלום");
    for mark in [
        '\u{200E}', '\u{200F}', '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}',
    ] {
        assert!(!text.contains(mark), "se insertó {mark:?}");
        assert!(!notes.contains(mark));
    }
}

#[test]
fn emoji_chord_pos_utf16() {
    let (file, _) = round_trip(&common::fixture("show-unicode.show"));
    let lines = file.show.slides.as_ref().unwrap().as_valid().unwrap()["s1"]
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
        .unwrap();
    let emoji_line = lines[0].as_valid().unwrap();
    let emoji_text = emoji_line.text.as_ref().unwrap().as_valid().unwrap()[0]
        .as_valid()
        .unwrap()
        .value
        .as_ref()
        .and_then(Lenient::as_str)
        .unwrap();
    let mut through_emoji = String::new();
    for ch in emoji_text.chars() {
        through_emoji.push(ch);
        if ch == '🎶' {
            break;
        }
    }
    let pos = emoji_line.chords.as_ref().unwrap().as_valid().unwrap()[0]
        .as_valid()
        .unwrap()
        .pos
        .as_ref()
        .unwrap();
    assert_eq!(pos, &Lenient::Valid(utf16_len(&through_emoji) as u64));
    assert_ne!(utf16_len(&through_emoji), through_emoji.chars().count());

    let combining = lines[1]
        .as_valid()
        .unwrap()
        .text
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()[0]
        .as_valid()
        .unwrap()
        .value
        .as_ref()
        .and_then(Lenient::as_str)
        .unwrap();
    assert!(combining.chars().any(|ch| ch == '\u{0301}'));
    let prefix: String = combining.chars().take(2).collect();
    assert_eq!(utf16_len(&prefix), 2);
    assert_eq!(
        lines[1]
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
            .as_u64(),
        Some(2)
    );

    let hebrew = lines[2]
        .as_valid()
        .unwrap()
        .text
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()[0]
        .as_valid()
        .unwrap()
        .value
        .as_ref()
        .and_then(Lenient::as_str)
        .unwrap();
    assert_eq!(hebrew, "שלום");
}

#[test]
fn legacy_keys_are_fields_not_extra() {
    let (file, _) = round_trip(&common::fixture("show-song.show"));
    let slide = file.show.slides.as_ref().unwrap().as_valid().unwrap()["verso"]
        .as_valid()
        .unwrap();
    let item = slide.items.as_ref().unwrap().as_valid().unwrap()[0]
        .as_valid()
        .unwrap();
    assert_eq!(
        item.timer_id.as_ref().and_then(Lenient::as_str),
        Some("timer-pre-1.5.0")
    );
    assert!(!item.extra.contains_key("timerId"));
    let layout = file.show.layouts.as_ref().unwrap().as_valid().unwrap()["principal"]
        .as_valid()
        .unwrap();
    assert!(layout.recording.as_ref().is_some());
    assert!(!layout.extra.contains_key("recording"));
    let path = file.show.media.as_ref().unwrap().as_valid().unwrap()["loop"]
        .as_valid()
        .unwrap()
        .path
        .as_ref()
        .unwrap();
    assert_eq!(path.as_str(), Some("C:\\Iglesia\\niños\\loop.mp4"));
}

#[test]
fn default_show_does_not_invent_keys() {
    let file = ShowFile {
        id: "vacio".into(),
        show: Show::default(),
        extra_elements: Vec::new(),
        root_duplicate_keys: Vec::new(),
    };
    let text = String::from_utf8(write_show(&file).unwrap()).unwrap();
    assert_eq!(text, "[\"vacio\",{}]");
    assert_eq!(file.show.origin(), "");
}

#[test]
fn origin_accessor_reads_the_value_when_present() {
    let file = parse_show(br#"["id",{"origin":"qa"}]"#).unwrap();
    assert_eq!(file.show.origin(), "qa");
}

#[test]
fn duplicate_known_key_strict_fails_compat_keeps_last() {
    let bytes = br#"["a",{"name":"x","name":"y"}]"#;
    let owned = *bytes;
    let strict = parse_show(bytes).unwrap_err();
    assert!(matches!(strict, ParseError::Shape { .. }), "{strict:?}");
    let message = match &strict {
        ParseError::Shape { message, .. } => message.as_str(),
        ParseError::Empty { .. }
        | ParseError::Syntax { .. }
        | ParseError::Encoding { .. }
        | ParseError::NotTuple { .. } => "",
    };
    assert!(message.contains("duplicate field"), "{message}");
    assert_eq!(bytes, &owned);

    let recovered = parse_show_compat(bytes).unwrap();
    let CompatShow::Recovered { file, warning } = recovered else {
        panic!("la clave repetida tenía que rescatarse, fue {recovered:?}");
    };
    assert_eq!(warning, CompatWarning::DuplicateKeys);
    assert_eq!(file.show.name.as_ref().and_then(Lenient::as_str), Some("y"));
    assert_eq!(bytes, &owned);

    let nested = br#"["a",{"slides":{"s":{"notes":"primero","notes":"ultimo"}}}]"#;
    let nested_owned = *nested;
    assert!(parse_show(nested).is_err());
    let recovered = parse_show_compat(nested).unwrap();
    let CompatShow::Recovered { file, warning } = recovered else {
        panic!("el slide también, fue {recovered:?}");
    };
    assert_eq!(warning, CompatWarning::DuplicateKeys);
    assert_eq!(
        file.show.slides.as_ref().unwrap().as_valid().unwrap()["s"]
            .as_valid()
            .unwrap()
            .notes
            .as_ref()
            .and_then(Lenient::as_str),
        Some("ultimo")
    );
    assert_eq!(nested, &nested_owned);

    // Una clave desconocida repetida ya entra en el estricto: gana la última.
    let unknown = parse_show(br#"["a",{"future":1,"future":2}]"#).unwrap();
    assert_eq!(unknown.show.extra["future"], 2);
}
