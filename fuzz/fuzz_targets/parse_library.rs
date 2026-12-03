//! Round-trip de la biblioteca con bytes arbitrarios.
//!
//! Misma propiedad que `crates/ih-model/tests/library_bytes.rs`, que es la
//! que corre `cargo test`. Este bin pide nightly y no entra en el CI.

#![no_main]

use ih_model::{
    parse_bible, parse_events, parse_overlays, parse_projects, parse_settings, parse_stage,
    parse_synced_settings, parse_templates, parse_themes, semantic_eq, write_bible, write_events,
    write_overlays, write_projects, write_settings, write_stage, write_synced_settings,
    write_templates, write_themes, ParseError, Parsed,
};
use libfuzzer_sys::fuzz_target;
use serde::Serialize;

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

fuzz_target!(|data: &[u8]| {
    round_trip(data, parse_bible, write_bible);
    round_trip(data, parse_projects, write_projects);
    round_trip(data, parse_settings, write_settings);
    round_trip(data, parse_synced_settings, write_synced_settings);
    round_trip(data, parse_themes, write_themes);
    round_trip(data, parse_overlays, write_overlays);
    round_trip(data, parse_templates, write_templates);
    round_trip(data, parse_stage, write_stage);
    round_trip(data, parse_events, write_events);
});
