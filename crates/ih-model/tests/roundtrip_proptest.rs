//! Round-trip de shows chicos generados. Sin `unsafe`.

use ih_model::{
    Chord, DiagnosticKind, IndexMap, Item, JsonValue, Layout, Lenient, Line, Presence, Show,
    ShowFile, Slide, SlideData, TextRun, Timestamps, parse_show, semantic_eq, write_show,
};
use proptest::prelude::*;
use serde_json::value::RawValue;
use serde_json::{Map, Number, Value};

fn txt(value: impl Into<String>) -> Presence<Lenient<String>> {
    Presence::Value(Lenient::Valid(value.into()))
}

fn loose<T>(value: T) -> Lenient<T> {
    Lenient::Valid(value)
}

fn loose_list<T>(items: Vec<T>) -> Lenient<Vec<Lenient<T>>> {
    Lenient::Valid(items.into_iter().map(Lenient::Valid).collect())
}

fn loose_map<V>(map: IndexMap<String, V>) -> Lenient<IndexMap<String, Lenient<V>>> {
    Lenient::Valid(
        map.into_iter()
            .map(|(key, value)| (key, Lenient::Valid(value)))
            .collect(),
    )
}

fn unicode_text(max_chars: usize) -> impl Strategy<Value = String> {
    proptest::collection::vec(any::<char>(), 0..=max_chars)
        .prop_map(|chars| chars.into_iter().collect())
}

fn extra_key() -> impl Strategy<Value = String> {
    let suffix = proptest::string::string_regex("[a-z0-9]{0,12}")
        .expect("regex de clave")
        .prop_map(|text| format!("zz_{text}"));
    prop_oneof![
        Just(String::new()),
        Just("ñ".to_string()),
        Just("🎶".to_string()),
        Just("שלום".to_string()),
        Just("a\u{0301}".to_string()),
        suffix,
        unicode_text(6).prop_map(|text| format!("zz_{text}")),
    ]
}

fn finite_f64() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(0.0_f64),
        Just(1.0),
        Just(0.1),
        Just(-1.5),
        proptest::num::f64::NORMAL,
        proptest::num::f64::SUBNORMAL,
    ]
}

fn json_leaf() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(|number| Value::Number(Number::from(number))),
        any::<u64>().prop_map(|number| Value::Number(Number::from(number))),
        finite_f64().prop_map(|number| {
            Value::Number(Number::from_f64(number).expect("el f64 generado es finito"))
        }),
        unicode_text(8).prop_map(Value::String),
        Just(Value::Array(Vec::new())),
        Just(Value::Object(Map::new())),
    ]
}

fn extra_map() -> impl Strategy<Value = IndexMap<String, JsonValue>> {
    proptest::collection::vec((extra_key(), json_leaf()), 0..=4).prop_map(|pairs| {
        let mut map = IndexMap::new();
        for (key, value) in pairs {
            map.insert(key, JsonValue::from(value));
        }
        map
    })
}

fn raw_number_token() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("1.5".to_string()),
        Just("-1".to_string()),
        Just("1e3".to_string()),
        Just("1E3".to_string()),
        Just("1.50".to_string()),
        Just("-0".to_string()),
        Just("-0.0".to_string()),
        Just("0.0".to_string()),
        Just("0e0".to_string()),
        Just("1e+2".to_string()),
        Just("2.5e-1".to_string()),
        Just("18446744073709551616".to_string()),
        (0u64..1_000_000, 0u64..1_000_000).prop_map(|(whole, frac)| format!("{whole}.{frac}")),
        (1i32..30, -12i32..12).prop_map(|(mantissa, exponent)| format!("{mantissa}e{exponent}")),
        (1u64..1_000_000).prop_map(|number| format!("-{number}")),
    ]
}

fn u64_field() -> impl Strategy<Value = Lenient<u64>> {
    prop_oneof![
        any::<u64>().prop_map(Lenient::Valid),
        raw_number_token().prop_map(|token| Lenient::Raw {
            raw: RawValue::from_string(token).expect("token de número JSON"),
            reason: DiagnosticKind::RawFallback,
        }),
    ]
}

fn field_keeps_token(text: &str, field: &str, token: &str) -> bool {
    let needle = format!("\"{field}\":{token}");
    text.match_indices(&needle).any(|(at, _)| {
        matches!(
            text.as_bytes().get(at + needle.len()),
            Some(b',' | b'}' | b']')
        )
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn proptest_roundtrip_small_show(
        name in "[A-Za-z0-9 ]{0,24}",
        line in "[A-Za-z ]{0,40}",
        created in 0u64..4_000_000_000_000,
        pos in 0u64..8_000,
    ) {
        let timestamps = Timestamps {
            created: Presence::Value(Lenient::Valid(created)),
            modified: Presence::Null,
            ..Timestamps::default()
        };
        let chord = Chord {
            id: Presence::Value(Lenient::Valid("c1".into())),
            key: Presence::Value(Lenient::Valid("G".into())),
            pos: Presence::Value(Lenient::Valid(pos)),
            ..Chord::default()
        };
        let text = TextRun {
            value: Presence::Value(Lenient::Valid(line)),
            style: Presence::Value(Lenient::Valid(String::new())),
            ..TextRun::default()
        };
        let row = Line {
            align: Presence::Value(Lenient::Valid(String::new())),
            text: Presence::Value(loose_list(vec![text])),
            chords: Presence::Value(loose_list(vec![chord])),
            ..Line::default()
        };
        let item = Item {
            style: Presence::Value(Lenient::Valid("left:0px;".into())),
            align: Presence::Value(Lenient::Valid(String::new())),
            lines: Presence::Value(loose_list(vec![row])),
            volume: Presence::Value(Lenient::Valid(0.5)),
            ..Item::default()
        };
        let slide = Slide {
            group: Presence::Value(Lenient::Valid("Verso".into())),
            color: Presence::Null,
            notes: Presence::Value(Lenient::Valid(String::new())),
            items: Presence::Value(loose_list(vec![item])),
            ..Slide::default()
        };
        let mut slides = IndexMap::new();
        slides.insert("s".into(), slide);

        let slide_ref = SlideData {
            id: Presence::Value(Lenient::Valid("s".into())),
            ..SlideData::default()
        };
        let layout = Layout {
            name: Presence::Value(Lenient::Valid("Default".into())),
            notes: Presence::Value(Lenient::Valid(String::new())),
            slides: Presence::Value(loose_list(vec![slide_ref])),
            ..Layout::default()
        };
        let mut layouts = IndexMap::new();
        layouts.insert("default".into(), layout);

        let show = Show {
            name: Presence::Value(Lenient::Valid(name)),
            timestamps: Presence::Value(loose(timestamps)),
            slides: Presence::Value(loose_map(slides)),
            layouts: Presence::Value(loose_map(layouts)),
            media: Presence::Value(loose_map(IndexMap::new())),
            ..Show::default()
        };
        let file = ShowFile {
            id: "prop".into(),
            show,
            extra_elements: Vec::new(),
            root_duplicate_keys: Vec::new(),
        };
        let written = write_show(&file).unwrap();
        let again = parse_show(&written).unwrap();
        let left = serde_json::to_value(&file).unwrap();
        let right = serde_json::to_value(&again).unwrap();
        prop_assert!(semantic_eq(&left, &right));
        let second = write_show(&again).unwrap();
        prop_assert_eq!(written, second);
    }

    #[test]
    fn proptest_roundtrip_extra_unicode_and_odd_numbers(
        name in unicode_text(12),
        line in unicode_text(24),
        created in u64_field(),
        pos in u64_field(),
        extra in extra_map(),
        chord_extra in extra_map(),
        volume in finite_f64(),
        category_null in any::<bool>(),
        with_items in any::<bool>(),
    ) {
        let created_token = created.raw_json().map(str::to_string);
        let pos_token = pos.raw_json().map(str::to_string);
        let timestamps = Timestamps {
            created: Presence::Value(created),
            modified: Presence::Null,
            used: Presence::Absent,
            ..Timestamps::default()
        };
        let chord = Chord {
            id: txt("c1"),
            key: txt("Rém"),
            pos: Presence::Value(pos),
            extra: chord_extra,
        };
        let text = TextRun {
            value: txt(line.clone()),
            style: txt(String::new()),
            ..TextRun::default()
        };
        let row = Line {
            align: txt(String::new()),
            text: Presence::Value(loose_list(vec![text])),
            chords: Presence::Value(loose_list(vec![chord])),
            ..Line::default()
        };
        let item = Item {
            style: txt("left:0px;"),
            align: txt(String::new()),
            lines: Presence::Value(loose_list(vec![row])),
            volume: Presence::Value(Lenient::Valid(volume)),
            ..Item::default()
        };
        let slide = Slide {
            group: txt("Verso"),
            color: Presence::Null,
            notes: txt(line),
            items: if with_items {
                Presence::Value(loose_list(vec![item]))
            } else {
                Presence::Value(loose_list(vec![]))
            },
            ..Slide::default()
        };
        let mut slides = IndexMap::new();
        slides.insert("s🎶".into(), slide);
        let layout = Layout {
            name: txt("Default"),
            notes: txt(String::new()),
            slides: Presence::Value(loose_list(Vec::<SlideData>::new())),
            ..Layout::default()
        };
        let mut layouts = IndexMap::new();
        layouts.insert("default".into(), layout);
        let show = Show {
            name: txt(name),
            category: if category_null {
                Presence::Null
            } else {
                txt("canción")
            },
            timestamps: Presence::Value(loose(timestamps)),
            slides: Presence::Value(loose_map(slides)),
            layouts: Presence::Value(loose_map(layouts)),
            media: Presence::Value(loose_map(IndexMap::new())),
            extra,
            ..Show::default()
        };
        let file = ShowFile {
            id: "prop".into(),
            show,
            extra_elements: vec![
                JsonValue::from(Value::Array(vec![])),
                JsonValue::from(Value::Null),
            ],
            root_duplicate_keys: Vec::new(),
        };
        let written = write_show(&file).unwrap();
        let text = String::from_utf8(written.clone()).unwrap();
        if let Some(token) = created_token.as_deref() {
            prop_assert!(
                field_keeps_token(&text, "created", token),
                "created no conservó {token} en {text}"
            );
        }
        if with_items && let Some(token) = pos_token.as_deref() {
            prop_assert!(
                field_keeps_token(&text, "pos", token),
                "pos no conservó {token} en {text}"
            );
        }
        let again = parse_show(&written).unwrap();
        let left = serde_json::to_value(&file).unwrap();
        let right = serde_json::to_value(&again).unwrap();
        prop_assert!(semantic_eq(&left, &right));
        let second = write_show(&again).unwrap();
        prop_assert_eq!(written, second);
    }
}
