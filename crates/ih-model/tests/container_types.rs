//! Contenedor con otro tipo JSON. El show entero no abre.
//!
//! Los escalares del review 6100653267 (`CCLI` numérico, `notes: 5`,
//! `private: "true"`, `created: "1700"`, `name: 12`) ya abren desde
//! `4fd4c5d4`. `Lenient<T>` no cubre un array donde va un objeto, un
//! objeto donde va un array, ni un escalar donde va un struct.
//! `JSON.parse` los acepta. FreeShow, en el import, a veces los coercea
//! (`items` que no es array pasa a `[]` en `fixShowIssues`).

use ih_model::{parse_show, write_show};

fn expect_kept(input: &str) {
    let file = parse_show(input.as_bytes()).unwrap_or_else(|error| panic!("parse: {error}"));
    let written = write_show(&file).unwrap();
    assert_eq!(
        written,
        input.as_bytes(),
        "{}",
        String::from_utf8_lossy(&written)
    );
}

macro_rules! rejected_container {
    ($name:ident, $json:literal) => {
        #[test]
        #[ignore = "bloqueante compat review 6100653267: Lenient<T>"]
        fn $name() {
            expect_kept($json);
        }
    };
}

rejected_container!(tags_object, r#"["id",{"metadata":{"tags":{}}}]"#);
rejected_container!(tags_string, r#"["id",{"metadata":{"tags":"hola"}}]"#);
rejected_container!(slides_array, r#"["id",{"slides":[]}]"#);
rejected_container!(slide_string, r#"["id",{"slides":{"s":"texto"}}]"#);
rejected_container!(slide_array, r#"["id",{"slides":{"s":[]}}]"#);
rejected_container!(slide_null, r#"["id",{"slides":{"s":null}}]"#);
rejected_container!(items_object, r#"["id",{"slides":{"s":{"items":{}}}}]"#);
rejected_container!(items_string, r#"["id",{"slides":{"s":{"items":"x"}}}]"#);
rejected_container!(items_number, r#"["id",{"slides":{"s":{"items":[5]}}}]"#);
rejected_container!(
    items_null_element,
    r#"["id",{"slides":{"s":{"items":[null]}}}]"#
);
rejected_container!(
    lines_object,
    r#"["id",{"slides":{"s":{"items":[{"lines":{}}]}}}]"#
);
rejected_container!(
    text_object,
    r#"["id",{"slides":{"s":{"items":[{"lines":[{"text":{}}]}]}}}]"#
);
rejected_container!(
    line_chords_object,
    r#"["id",{"slides":{"s":{"items":[{"lines":[{"chords":{}}]}]}}}]"#
);
rejected_container!(layouts_array, r#"["id",{"layouts":[]}]"#);
rejected_container!(layout_string, r#"["id",{"layouts":{"L":"x"}}]"#);
rejected_container!(
    layout_slides_object,
    r#"["id",{"layouts":{"L":{"slides":{}}}}]"#
);
rejected_container!(media_array, r#"["id",{"media":[]}]"#);
rejected_container!(media_string, r#"["id",{"media":{"m":"x"}}]"#);
rejected_container!(settings_string, r#"["id",{"settings":"x"}]"#);
rejected_container!(settings_array, r#"["id",{"settings":[]}]"#);
rejected_container!(timestamps_array, r#"["id",{"timestamps":[]}]"#);
rejected_container!(timestamps_string, r#"["id",{"timestamps":"x"}]"#);
rejected_container!(meta_array, r#"["id",{"meta":[]}]"#);
rejected_container!(meta_string, r#"["id",{"meta":"x"}]"#);
rejected_container!(meta_number, r#"["id",{"meta":5}]"#);
rejected_container!(reference_string, r#"["id",{"reference":"x"}]"#);
rejected_container!(reference_array, r#"["id",{"reference":[]}]"#);
rejected_container!(
    resolution_array,
    r#"["id",{"slides":{"s":{"settings":{"resolution":[]}}}}]"#
);
rejected_container!(
    resolution_string,
    r#"["id",{"slides":{"s":{"settings":{"resolution":"hd"}}}}]"#
);
rejected_container!(fonts_object, r#"["id",{"settings":{"customFonts":{}}}]"#);
rejected_container!(
    fonts_string_element,
    r#"["id",{"settings":{"customFonts":["Arial"]}}]"#
);
rejected_container!(
    fonts_null_element,
    r#"["id",{"settings":{"customFonts":[null]}}]"#
);
rejected_container!(midi_array, r#"["id",{"midi":[]}]"#);
rejected_container!(cloud_array, r#"["id",{"media":{"m":{"cloud":[]}}}]"#);
rejected_container!(
    chord_style_string,
    r#"["id",{"slides":{"s":{"items":[{"chords":"x"}]}}}]"#
);
rejected_container!(
    slide_settings_string,
    r#"["id",{"slides":{"s":{"settings":"x"}}}]"#
);
rejected_container!(metadata_string, r#"["id",{"metadata":"x"}]"#);
rejected_container!(metadata_array, r#"["id",{"metadata":[]}]"#);
rejected_container!(
    children_object,
    r#"["id",{"slides":{"s":{"children":{}}}}]"#
);
rejected_container!(
    effects_object,
    r#"["id",{"layouts":{"L":{"slides":[{"effects":{}}]}}}]"#
);
rejected_container!(
    audio_object,
    r#"["id",{"layouts":{"L":{"slides":[{"audio":{}}]}}}]"#
);
rejected_container!(
    layout_bindings_object,
    r#"["id",{"layouts":{"L":{"slides":[{"bindings":{}}]}}}]"#
);
rejected_container!(
    text_string,
    r#"["id",{"slides":{"s":{"items":[{"lines":[{"text":"hola"}]}]}}}]"#
);
rejected_container!(
    text_number,
    r#"["id",{"slides":{"s":{"items":[{"lines":[{"text":[5]}]}]}}}]"#
);
rejected_container!(
    line_chords_string,
    r#"["id",{"slides":{"s":{"items":[{"lines":[{"chords":"G"}]}]}}}]"#
);
rejected_container!(
    chord_number,
    r#"["id",{"slides":{"s":{"items":[{"lines":[{"chords":[8]}]}]}}}]"#
);
rejected_container!(
    layout_slide_number,
    r#"["id",{"layouts":{"L":{"slides":[5]}}}]"#
);
rejected_container!(
    layout_slide_null,
    r#"["id",{"layouts":{"L":{"slides":[null]}}}]"#
);
