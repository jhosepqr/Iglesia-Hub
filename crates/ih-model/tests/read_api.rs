//! La raíz de la tupla es un objeto, y leer un `Raw` no entra en pánico.

use ih_model::{DiagnosticKind, ParseError, parse_show, parse_show_compat, write_show};

#[test]
fn show_root_rejects_null_array_and_string() {
    for input in [r#"["id",null]"#, r#"["id",[1,2]]"#, r#"["id","x"]"#] {
        let strict = parse_show(input.as_bytes()).expect_err(input);
        assert!(
            matches!(strict, ParseError::Shape { .. }),
            "{input}: {strict:?}"
        );
        let compat = parse_show_compat(input.as_bytes()).expect_err(input);
        assert!(
            matches!(compat, ParseError::Shape { .. }),
            "{input} compat: {compat:?}"
        );
    }
}

#[test]
fn raw_fields_are_read_through_options() {
    let input = r#"["id",{"name":12,"origin":7,"private":"true","locked":true,"category":false,"settings":[],"timestamps":{"created":1.50,"modified":10},"slides":{"s":{"notes":5,"items":[5,{"volume":"1","speed":1.5}]}}}]"#;
    let file = parse_show(input.as_bytes()).expect("el show abre");
    assert_eq!(file.show.origin(), "");
    assert!(file.show.id.is_absent());
    assert!(!file.show.name.is_absent());

    let name = file.show.name.as_ref().expect("name está");
    assert!(name.as_valid().is_none());
    assert!(name.as_str().is_none());
    assert_eq!(name.raw_json(), Some("12"));
    assert_eq!(name.as_raw().map(|raw| raw.get()), Some("12"));

    let private = file.show.private.as_ref().expect("private está");
    assert!(private.as_valid().is_none());
    assert!(private.as_bool().is_none());
    assert_eq!(private.raw_json(), Some("\"true\""));

    let locked = file.show.locked.as_ref().expect("locked está");
    assert_eq!(locked.as_bool(), Some(true));
    assert!(locked.as_raw().is_none());
    assert!(locked.raw_json().is_none());

    let category = file.show.category.as_ref().expect("category está");
    assert!(category.as_str().is_none());
    assert!(category.as_valid().is_none());

    let timestamps = file
        .show
        .timestamps
        .as_ref()
        .expect("timestamps está")
        .as_valid()
        .expect("timestamps es objeto");
    let created = timestamps.created.as_ref().expect("created está");
    assert!(created.as_u64().is_none());
    assert!(created.as_valid().is_none());
    assert_eq!(created.raw_json(), Some("1.50"));
    assert!(created.as_raw().is_some());
    let modified = timestamps.modified.as_ref().expect("modified está");
    assert_eq!(modified.as_u64(), Some(10));
    assert!(modified.as_raw().is_none());

    let settings = file.show.settings.as_ref().expect("settings está");
    assert!(settings.as_valid().is_none());
    assert_eq!(settings.raw_json(), Some("[]"));
    assert!(settings.as_raw().is_some());

    let slide = file
        .show
        .slides
        .as_ref()
        .expect("slides está")
        .as_valid()
        .expect("slides es mapa")
        .get("s")
        .expect("slide s")
        .as_valid()
        .expect("el slide es objeto");
    let notes = slide.notes.as_ref().expect("notes está");
    assert!(notes.as_str().is_none());
    assert_eq!(notes.raw_json(), Some("5"));

    let items = slide
        .items
        .as_ref()
        .expect("items está")
        .as_valid()
        .expect("items es lista");
    assert!(items[0].as_valid().is_none());
    assert!(items[0].as_raw().is_some());
    let item = items[1].as_valid().expect("el segundo item es objeto");
    let volume = item.volume.as_ref().expect("volume está");
    assert!(volume.as_f64().is_none());
    assert_eq!(volume.raw_json(), Some("\"1\""));
    assert!(volume.as_raw().is_some());
    let speed = item.speed.as_ref().expect("speed está");
    assert_eq!(speed.as_f64(), Some(1.5));
    assert!(speed.as_valid().is_some());

    let diagnostics = file.diagnostics();
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.path == "name" && diagnostic.kind == DiagnosticKind::TypeMismatch
    }));
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.path == "timestamps.created" && diagnostic.kind == DiagnosticKind::RawFallback
    }));
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.path == "settings" && diagnostic.kind == DiagnosticKind::TypeMismatch
    }));
    assert_eq!(
        write_show(&file).expect("reescribe").as_slice(),
        input.as_bytes()
    );
}
