//! Rutas de los diagnósticos y grafía que el last-wins no puede pisar.

use ih_model::{DiagnosticKind, parse_show, parse_show_parsed, write_show};

fn one(input: &str) -> (String, DiagnosticKind) {
    let parsed = parse_show_parsed(input.as_bytes()).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        write_show(&parsed.value).unwrap(),
        input.as_bytes(),
        "{input}"
    );
    assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
    let diagnostic = &parsed.diagnostics[0];
    (diagnostic.path.clone(), diagnostic.kind)
}

#[test]
fn each_wrong_container_opens_with_its_path() {
    let cases = [
        (r#"["id",{"metadata":{"tags":{}}}]"#, "metadata.tags"),
        (r#"["id",{"metadata":{"tags":"hola"}}]"#, "metadata.tags"),
        (r#"["id",{"slides":[]}]"#, "slides"),
        (r#"["id",{"slides":{"s":"texto"}}]"#, "slides.s"),
        (r#"["id",{"slides":{"s":[]}}]"#, "slides.s"),
        (r#"["id",{"slides":{"s":null}}]"#, "slides.s"),
        (r#"["id",{"slides":{"s":{"items":{}}}}]"#, "slides.s.items"),
        (r#"["id",{"slides":{"s":{"items":"x"}}}]"#, "slides.s.items"),
        (
            r#"["id",{"slides":{"s":{"items":[5]}}}]"#,
            "slides.s.items[0]",
        ),
        (
            r#"["id",{"slides":{"s":{"items":[null]}}}]"#,
            "slides.s.items[0]",
        ),
        (
            r#"["id",{"slides":{"s":{"items":[{"lines":{}}]}}}]"#,
            "slides.s.items[0].lines",
        ),
        (
            r#"["id",{"slides":{"s":{"items":[{"lines":[{"text":{}}]}]}}}]"#,
            "slides.s.items[0].lines[0].text",
        ),
        (
            r#"["id",{"slides":{"s":{"items":[{"lines":[{"chords":{}}]}]}}}]"#,
            "slides.s.items[0].lines[0].chords",
        ),
        (r#"["id",{"layouts":[]}]"#, "layouts"),
        (r#"["id",{"layouts":{"L":"x"}}]"#, "layouts.L"),
        (
            r#"["id",{"layouts":{"L":{"slides":{}}}}]"#,
            "layouts.L.slides",
        ),
        (r#"["id",{"media":[]}]"#, "media"),
        (r#"["id",{"media":{"m":"x"}}]"#, "media.m"),
        (r#"["id",{"settings":"x"}]"#, "settings"),
        (r#"["id",{"settings":[]}]"#, "settings"),
        (r#"["id",{"timestamps":[]}]"#, "timestamps"),
        (r#"["id",{"timestamps":"x"}]"#, "timestamps"),
        (r#"["id",{"meta":[]}]"#, "meta"),
        (r#"["id",{"meta":"x"}]"#, "meta"),
        (r#"["id",{"meta":5}]"#, "meta"),
        (r#"["id",{"reference":"x"}]"#, "reference"),
        (r#"["id",{"reference":[]}]"#, "reference"),
        (
            r#"["id",{"slides":{"s":{"settings":{"resolution":[]}}}}]"#,
            "slides.s.settings.resolution",
        ),
        (
            r#"["id",{"slides":{"s":{"settings":{"resolution":"hd"}}}}]"#,
            "slides.s.settings.resolution",
        ),
        (
            r#"["id",{"settings":{"customFonts":{}}}]"#,
            "settings.customFonts",
        ),
        (
            r#"["id",{"settings":{"customFonts":["Arial"]}}]"#,
            "settings.customFonts[0]",
        ),
        (
            r#"["id",{"settings":{"customFonts":[null]}}]"#,
            "settings.customFonts[0]",
        ),
        (r#"["id",{"midi":[]}]"#, "midi"),
        (r#"["id",{"media":{"m":{"cloud":[]}}}]"#, "media.m.cloud"),
        (
            r#"["id",{"slides":{"s":{"items":[{"chords":"x"}]}}}]"#,
            "slides.s.items[0].chords",
        ),
        (
            r#"["id",{"slides":{"s":{"settings":"x"}}}]"#,
            "slides.s.settings",
        ),
        (r#"["id",{"metadata":"x"}]"#, "metadata"),
        (r#"["id",{"metadata":[]}]"#, "metadata"),
        (
            r#"["id",{"slides":{"s":{"children":{}}}}]"#,
            "slides.s.children",
        ),
        (
            r#"["id",{"layouts":{"L":{"slides":[{"effects":{}}]}}}]"#,
            "layouts.L.slides[0].effects",
        ),
        (
            r#"["id",{"layouts":{"L":{"slides":[{"audio":{}}]}}}]"#,
            "layouts.L.slides[0].audio",
        ),
        (
            r#"["id",{"layouts":{"L":{"slides":[{"bindings":{}}]}}}]"#,
            "layouts.L.slides[0].bindings",
        ),
        (
            r#"["id",{"slides":{"s":{"items":[{"lines":[{"text":"hola"}]}]}}}]"#,
            "slides.s.items[0].lines[0].text",
        ),
        (
            r#"["id",{"slides":{"s":{"items":[{"lines":[{"text":[5]}]}]}}}]"#,
            "slides.s.items[0].lines[0].text[0]",
        ),
        (
            r#"["id",{"slides":{"s":{"items":[{"lines":[{"chords":"G"}]}]}}}]"#,
            "slides.s.items[0].lines[0].chords",
        ),
        (
            r#"["id",{"slides":{"s":{"items":[{"lines":[{"chords":[8]}]}]}}}]"#,
            "slides.s.items[0].lines[0].chords[0]",
        ),
        (
            r#"["id",{"layouts":{"L":{"slides":[5]}}}]"#,
            "layouts.L.slides[0]",
        ),
        (
            r#"["id",{"layouts":{"L":{"slides":[null]}}}]"#,
            "layouts.L.slides[0]",
        ),
    ];
    for (input, path) in cases {
        let (got, kind) = one(input);
        assert_eq!(got, path, "{input}");
        assert_eq!(kind, DiagnosticKind::TypeMismatch, "{input}");
    }
}

#[test]
fn duplicate_key_in_a_subtree_keeps_sibling_spelling() {
    let input = r#"["id",{"timestamps":{"created":1.50},"slides":{"s":{"notes":"primero","notes":"ultimo"}}}]"#;
    let strict = parse_show(input.as_bytes()).unwrap_err();
    assert!(strict.to_string().contains("duplicate field"), "{strict}");

    let parsed = parse_show_parsed(input.as_bytes()).unwrap();
    let duplicate = parsed
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.kind == DiagnosticKind::DuplicateKey)
        .unwrap_or_else(|| panic!("{:?}", parsed.diagnostics));
    assert_eq!(duplicate.path, "slides.s");
    assert!(duplicate.message.contains("notes"), "{}", duplicate.message);

    let written = String::from_utf8(write_show(&parsed.value).unwrap()).unwrap();
    assert_eq!(
        written,
        r#"["id",{"timestamps":{"created":1.50},"slides":{"s":{"notes":"ultimo"}}}]"#
    );
    assert!(!written.contains("primero"), "{written}");
}

#[test]
fn clean_show_rewrites_bytes_and_reports_only_real_raw_tokens() {
    let canonical =
        r#"["spell-2",{"name":"ok","timestamps":{"created":9007199254740993},"slides":{}}]"#;
    let parsed = parse_show_parsed(canonical.as_bytes()).unwrap();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    assert_eq!(write_show(&parsed.value).unwrap(), canonical.as_bytes());

    // `1.50` no es un u64 canónico: se conserva y avisa. El entero grande
    // sí entra en `Valid` y no suma un diagnóstico.
    let spelled = r#"["spell-1",{"timestamps":{"created":9007199254740993},"slides":{"s":{"items":[{"lines":[{"chords":[{"pos":1.50}]}]}]}}}]"#;
    let parsed = parse_show_parsed(spelled.as_bytes()).unwrap();
    assert_eq!(write_show(&parsed.value).unwrap(), spelled.as_bytes());
    assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
    assert_eq!(
        parsed.diagnostics[0].path,
        "slides.s.items[0].lines[0].chords[0].pos"
    );
    assert_eq!(parsed.diagnostics[0].kind, DiagnosticKind::RawFallback);
    assert!(
        parsed
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.kind != DiagnosticKind::DuplicateKey)
    );
}
