//! Bytes arbitrarios contra `.fsb` y la biblioteca. M22.
//!
//! `ParseError` es una entrada inválida. Si el parse es `Ok`, escribir y
//! volver a leer no paniquea. `semantic_eq` se pide cuando los dos
//! `to_value` cierran. Los dos `Err` también cierran: es el caso de M10.
//! Un solo lado `Err` es un fallo del round-trip.
//!
//! `parse_fsb` no se reparsea para pedir igualdad. `importFSB` hace
//! `bible[1] || bible`, así que `[[1,2],[3,4]]` deja el body en `[3,4]`
//! y un segundo parse devolvería `4`.

use ih_model::{
    ParseError, Parsed, parse_bible, parse_events, parse_fsb, parse_overlays, parse_projects,
    parse_settings, parse_stage, parse_synced_settings, parse_templates, parse_themes, semantic_eq,
    write_bible, write_events, write_overlays, write_projects, write_settings, write_stage,
    write_synced_settings, write_templates, write_themes,
};
use proptest::prelude::*;
use serde::Serialize;
use std::path::Path;

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn bytes_arbitrarios() -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(any::<u8>(), 0..=2048)
}

fn round_trip<T: Serialize>(
    bytes: &[u8],
    parse: fn(&[u8]) -> Result<Parsed<T>, ParseError>,
    write: fn(&T) -> Result<Vec<u8>, ParseError>,
) {
    let Ok(parsed) = parse(bytes) else {
        return;
    };
    let written = match write(&parsed.value) {
        Ok(bytes) => bytes,
        Err(error) => panic!("write después de un parse Ok: {error}"),
    };
    let again = match parse(&written) {
        Ok(parsed) => parsed,
        Err(error) => panic!("reparse del write: {error}"),
    };
    match (
        serde_json::to_value(&parsed.value),
        serde_json::to_value(&again.value),
    ) {
        (Ok(left), Ok(right)) => {
            assert!(
                semantic_eq(&left, &right),
                "semantic_eq falló en el roundtrip"
            );
        }
        (Err(_), Err(_)) => {}
        (Ok(_), Err(error)) | (Err(error), Ok(_)) => {
            panic!("to_value asimétrico después del roundtrip: {error}");
        }
    }
}

fn fsb_no_paniquea(bytes: &[u8]) {
    if let Ok(file) = parse_fsb(bytes) {
        let _ = serde_json::to_value(&file.body);
        let _ = file.id.as_deref();
    }
}

#[test]
fn los_fixtures_de_la_biblioteca_cierran() {
    round_trip(&fixture("bible-mini.fsb"), parse_bible, write_bible);
    round_trip(&fixture("bible-bare.json"), parse_bible, write_bible);
    round_trip(&fixture("projects.json"), parse_projects, write_projects);
    round_trip(
        &fixture("settings-outputs.json"),
        parse_settings,
        write_settings,
    );
    round_trip(
        &fixture("settings-synced.json"),
        parse_synced_settings,
        write_synced_settings,
    );
    round_trip(&fixture("themes.json"), parse_themes, write_themes);
    round_trip(&fixture("overlays.json"), parse_overlays, write_overlays);
    round_trip(&fixture("templates.json"), parse_templates, write_templates);
    round_trip(&fixture("stage.json"), parse_stage, write_stage);
    round_trip(&fixture("events.json"), parse_events, write_events);
    for name in ["bible-mini.fsb", "bible-bare.json", "projects.json"] {
        fsb_no_paniquea(&fixture(name));
    }
}

#[test]
fn un_array_anidado_no_se_reparsea_como_fsb() {
    let file = parse_fsb(b"[[1,2],[3,4]]").expect("el array es un .fsb suelto");
    assert!(file.id.is_none());
    assert_eq!(file.body, serde_json::json!([3, 4]));
    let otra = parse_fsb(&serde_json::to_vec(&file.body).expect("body")).expect("reparse");
    assert_eq!(otra.body, serde_json::json!(4));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn bytes_de_biblia(bytes in bytes_arbitrarios()) {
        round_trip(&bytes, parse_bible, write_bible);
        fsb_no_paniquea(&bytes);
    }

    #[test]
    fn bytes_de_proyectos(bytes in bytes_arbitrarios()) {
        round_trip(&bytes, parse_projects, write_projects);
    }

    #[test]
    fn bytes_de_settings(bytes in bytes_arbitrarios()) {
        round_trip(&bytes, parse_settings, write_settings);
    }

    #[test]
    fn bytes_de_settings_sincronizados(bytes in bytes_arbitrarios()) {
        round_trip(&bytes, parse_synced_settings, write_synced_settings);
    }

    #[test]
    fn bytes_de_temas(bytes in bytes_arbitrarios()) {
        round_trip(&bytes, parse_themes, write_themes);
    }

    #[test]
    fn bytes_de_overlays(bytes in bytes_arbitrarios()) {
        round_trip(&bytes, parse_overlays, write_overlays);
    }

    #[test]
    fn bytes_de_templates(bytes in bytes_arbitrarios()) {
        round_trip(&bytes, parse_templates, write_templates);
    }

    #[test]
    fn bytes_de_escenario(bytes in bytes_arbitrarios()) {
        round_trip(&bytes, parse_stage, write_stage);
    }

    #[test]
    fn bytes_de_eventos(bytes in bytes_arbitrarios()) {
        round_trip(&bytes, parse_events, write_events);
    }
}
