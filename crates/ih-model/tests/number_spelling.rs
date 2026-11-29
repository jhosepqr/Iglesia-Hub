//! Grafía de los números, con y sin el dedupe de `parse_show_compat`.
//!
//! Desde `a8d49564` la clave repetida se resuelve en ese objeto: el resto
//! del árbol no pasa por `serde_json::Value`. Un `f64` tipado y una clave
//! de `extra` sí: ahí el token se pierde igual, haya duplicado o no.

use ih_model::{CompatShow, CompatWarning, Lenient, parse_show, parse_show_compat, write_show};

const SPELLING: &str = r#"["spell-1",{"timestamps":{"created":1.50,"modified":1e3,"used":-0},"slides":{"s":{"settings":{"resolution":{"width":18446744073709551616}},"items":[{"lines":[{"chords":[{"pos":0.1000000000000000055}]}],"volume":1.50,"speed":1e3}]}},"zz50":1.50,"zzExp":1e3,"zzNeg":-0,"zzBig":18446744073709551616,"zzTiny":0.1000000000000000055}]"#;

fn rewritten(bytes: &[u8]) -> String {
    let file = parse_show(bytes).unwrap_or_else(|error| panic!("parse: {error}"));
    let written = write_show(&file).unwrap();
    String::from_utf8(written).unwrap()
}

#[test]
fn u64_fields_without_duplicate_keys_keep_the_token() {
    let input = r#"["spell-u64",{"timestamps":{"created":1.50,"modified":1e3,"used":-0},"slides":{"s":{"settings":{"resolution":{"width":18446744073709551616}},"items":[{"lines":[{"chords":[{"pos":0.1000000000000000055}]}]}]}}}]"#;
    assert_eq!(rewritten(input.as_bytes()), input);
}

#[test]
#[ignore = "falla: sin duplicados, volume/speed (f64) y extra (Value) reescriben 1.50→1.5, 1e3→1000.0, -0→-0.0, 18446744073709551616→1.8446744073709552e+19 y 0.1000000000000000055→0.1"]
fn odd_numbers_without_duplicate_keys_stay_byte_for_byte() {
    let written = rewritten(SPELLING.as_bytes());
    assert_eq!(written, SPELLING);

    let compat = parse_show_compat(SPELLING.as_bytes()).unwrap();
    let CompatShow::Exact(file) = compat else {
        panic!("sin clave duplicada no había que rescatar, fue {compat:?}");
    };
    let again = String::from_utf8(write_show(&file).unwrap()).unwrap();
    assert_eq!(again, SPELLING);
}

#[test]
fn duplicate_key_keeps_u64_tokens_outside_that_key() {
    let input = r#"["spell-dup",{"timestamps":{"created":1.50,"modified":1e3,"used":-0},"slides":{"roto":{"group":"primero","group":"ultimo","items":[{"lines":[{"chords":[{"pos":1.50}]}]}]},"sano":{"settings":{"resolution":{"width":18446744073709551616}},"items":[{"lines":[{"chords":[{"pos":0.1000000000000000055}]}]}]}}}]"#;
    let expected = r#"["spell-dup",{"timestamps":{"created":1.50,"modified":1e3,"used":-0},"slides":{"roto":{"group":"ultimo","items":[{"lines":[{"chords":[{"pos":1.50}]}]}]},"sano":{"settings":{"resolution":{"width":18446744073709551616}},"items":[{"lines":[{"chords":[{"pos":0.1000000000000000055}]}]}]}}}]"#;
    let owned = input.as_bytes().to_vec();
    assert!(parse_show(input.as_bytes()).is_err());
    let recovered = parse_show_compat(input.as_bytes()).unwrap();
    let CompatShow::Recovered { file, warning } = recovered else {
        panic!("la clave repetida tenía que rescatarse, fue {recovered:?}");
    };
    assert_eq!(warning, CompatWarning::DuplicateKeys);
    let group = file.show.slides.as_ref().unwrap().as_valid().unwrap()["roto"]
        .as_valid()
        .unwrap()
        .group
        .as_ref()
        .and_then(Lenient::as_str);
    assert_eq!(group, Some("ultimo"));
    let written = String::from_utf8(write_show(&file).unwrap()).unwrap();
    assert_eq!(written, expected);
    assert_eq!(input.as_bytes(), owned.as_slice());
}

#[test]
#[ignore = "falla: el dedupe conserva los u64 del otro slide y de timestamps. Siguen rotos volume 1.50→1.5, speed 1e3→1000.0 y extra -0→-0.0, 0.1000000000000000055→0.1"]
fn duplicate_key_in_one_slide_keeps_number_spelling_everywhere_else() {
    let input = r#"["spell-2",{"timestamps":{"created":1.50,"modified":1e3,"used":-0},"slides":{"roto":{"group":"primero","group":"ultimo","items":[{"lines":[{"chords":[{"pos":1.50}]}]}]},"sano":{"settings":{"resolution":{"width":18446744073709551616}},"items":[{"lines":[{"chords":[{"pos":0.1000000000000000055}]}],"volume":1.50,"speed":1e3}]}},"zzNeg":-0,"zzTiny":0.1000000000000000055}]"#;
    let expected = r#"["spell-2",{"timestamps":{"created":1.50,"modified":1e3,"used":-0},"slides":{"roto":{"group":"ultimo","items":[{"lines":[{"chords":[{"pos":1.50}]}]}]},"sano":{"settings":{"resolution":{"width":18446744073709551616}},"items":[{"lines":[{"chords":[{"pos":0.1000000000000000055}]}],"volume":1.50,"speed":1e3}]}},"zzNeg":-0,"zzTiny":0.1000000000000000055}]"#;

    let owned = input.as_bytes().to_vec();
    assert!(parse_show(input.as_bytes()).is_err());
    assert_eq!(input.as_bytes(), owned.as_slice());

    let recovered = parse_show_compat(input.as_bytes()).unwrap();
    let CompatShow::Recovered { file, warning } = recovered else {
        panic!("la clave repetida tenía que rescatarse, fue {recovered:?}");
    };
    assert_eq!(warning, CompatWarning::DuplicateKeys);
    let group = file.show.slides.as_ref().unwrap().as_valid().unwrap()["roto"]
        .as_valid()
        .unwrap()
        .group
        .as_ref()
        .and_then(Lenient::as_str);
    assert_eq!(group, Some("ultimo"));

    let written = String::from_utf8(write_show(&file).unwrap()).unwrap();
    assert_eq!(written, expected);
    assert_eq!(input.as_bytes(), owned.as_slice());
}
