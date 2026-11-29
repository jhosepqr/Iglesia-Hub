//! Golden de §16. Texto inventado o el de `createDefaultShow` ("Welcome").

mod common;

use common::{fixture, round_trip};
use ih_model::{Lenient, Presence};
use serde_json::Value;

fn show_object(text: &str) -> serde_json::Map<String, Value> {
    let value: Value = serde_json::from_str(text).unwrap();
    value.get(1).unwrap().as_object().unwrap().clone()
}

#[test]
fn golden_show_files_round_trip() {
    for name in [
        "show-empty.show",
        "show-welcome.show",
        "show-song.show",
        "show-unicode.show",
        "show-unknown.show",
        "show-missing.show",
        "show-bom.show",
    ] {
        let _ = round_trip(&fixture(name));
    }
}

#[test]
fn show_empty_matches_show_obj() {
    // `ShowObj`: name vacío, private false, category null, quickAccess {},
    // meta {}, slides {}, un layout con slides vacíos, media {}. El id del
    // layout y `created` están fijos: el constructor usa `uid()` y `Date.now()`.
    // `template` queda en "default" cuando existe el template de fábrica.
    let (file, text) = round_trip(&fixture("show-empty.show"));
    assert_eq!(file.show.name.as_ref().and_then(Lenient::as_str), Some(""));
    assert_eq!(file.show.private, Presence::Value(Lenient::Valid(false)));
    assert_eq!(file.show.category, Presence::Null);
    assert!(text.contains("\"private\":false"), "{text}");
    assert!(text.contains("\"category\":null"), "{text}");
    assert!(text.contains("\"quickAccess\":{}"), "{text}");
    assert!(text.contains("\"meta\":{}"), "{text}");
    assert!(text.contains("\"slides\":{}"), "{text}");
    assert!(text.contains("\"media\":{}"), "{text}");
    let layout = file.show.layouts.as_ref().unwrap().as_valid().unwrap()["layout-1"]
        .as_valid()
        .unwrap();
    assert_eq!(
        layout.name.as_ref().and_then(Lenient::as_str),
        Some("Default")
    );
    assert_eq!(
        layout
            .slides
            .as_ref()
            .and_then(Lenient::as_valid)
            .map(|slides| slides.len()),
        Some(0)
    );
}

#[test]
fn show_welcome_matches_create_default_show() {
    // Textos de `createDefaultShow`: `example.welcome` → "Welcome",
    // `example.welcome!` → "Welcome!", `example.default` → "Default".
    let (file, _) = round_trip(&fixture("show-welcome.show"));
    assert_eq!(file.id, "default");
    assert_eq!(
        file.show.name.as_ref().and_then(Lenient::as_str),
        Some("Welcome")
    );
    assert_eq!(
        file.show.category.as_ref().and_then(Lenient::as_str),
        Some("presentation")
    );
    let settings = file.show.settings.as_ref().unwrap().as_valid().unwrap();
    assert_eq!(
        settings.active_layout.as_ref().and_then(Lenient::as_str),
        Some("default")
    );
    assert_eq!(
        settings.template.as_ref().and_then(Lenient::as_str),
        Some("header")
    );
    let item = file.show.slides.as_ref().unwrap().as_valid().unwrap()["one"]
        .as_valid()
        .unwrap()
        .items
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()[0]
        .as_valid()
        .unwrap();
    let value = item.lines.as_ref().unwrap().as_valid().unwrap()[0]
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
        .and_then(Lenient::as_str);
    assert_eq!(value, Some("Welcome!"));
    assert_eq!(
        item.style.as_ref().and_then(Lenient::as_str),
        Some("top:428.50px;left:208.50px;height:220px;width:1500px;")
    );
}

#[test]
fn unknown_field_roundtrip() {
    let (file, text) = round_trip(&fixture("show-unknown.show"));
    assert_eq!(
        file.show.extra["futureField"]
            .get("note")
            .and_then(|value| value.as_str()),
        Some("ñ")
    );
    let slide = file.show.slides.as_ref().unwrap().as_valid().unwrap()["one"]
        .as_valid()
        .unwrap();
    assert_eq!(slide.extra["futureField"], "desde-el-futuro");
    let item = slide.items.as_ref().unwrap().as_valid().unwrap()[0]
        .as_valid()
        .unwrap();
    assert_eq!(
        item.extra["futureField"]
            .get("n")
            .and_then(|value| value.as_i64()),
        Some(1)
    );
    assert!(text.contains("\"futureField\""), "{text}");
}

#[test]
fn missing_key_is_not_invented() {
    let (file, text) = round_trip(&fixture("show-missing.show"));
    assert_eq!(file.show.meta, Presence::Absent);
    assert_eq!(file.show.quick_access, Presence::Absent);
    let show = show_object(&text);
    assert!(!show.contains_key("meta"), "{text}");
    assert!(!show.contains_key("quickAccess"), "{text}");
}

#[test]
fn show_song_has_two_groups_chords_and_ccli() {
    let (file, text) = round_trip(&fixture("show-song.show"));
    let slides = file.show.slides.as_ref().unwrap().as_valid().unwrap();
    assert_eq!(
        slides["verso"]
            .as_valid()
            .unwrap()
            .group
            .as_ref()
            .and_then(Lenient::as_str),
        Some("Verso")
    );
    assert_eq!(
        slides["estribillo"]
            .as_valid()
            .unwrap()
            .group
            .as_ref()
            .and_then(Lenient::as_str),
        Some("Estribillo")
    );
    let ccli = file
        .show
        .meta
        .as_ref()
        .unwrap()
        .as_valid()
        .unwrap()
        .ccli
        .as_ref()
        .unwrap();
    assert_eq!(ccli.as_str(), Some("7654321"));
    assert!(text.contains("\"CCLI\":\"7654321\""), "{text}");
    let pos = slides["verso"]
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
        .unwrap();
    assert_eq!(pos.as_u64(), Some(0));
    assert!(text.contains("\"pos\":0"), "{text}");
    assert!(!text.contains("\"pos\":0.0"), "{text}");
}
