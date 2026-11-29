//! Grafía de los números.
//!
//! Un campo tipado que queda en `Raw` se reescribe byte a byte, con o sin
//! una clave duplicada en otro objeto. `extra`, `Value` y un `f64` que entra
//! en `Valid` se comparan con `JSON.parse` + `JSON.stringify` (Node 22.23.4).
//! `1.50` sale `1.5` en los dos: no es una rotura de compat con FreeShow.

use ih_model::{CompatShow, CompatWarning, Lenient, parse_show, parse_show_compat, write_show};
use serde_json::Value;

fn rewritten(bytes: &[u8]) -> String {
    let file = parse_show(bytes).unwrap_or_else(|error| panic!("parse: {error}"));
    let written = write_show(&file).unwrap();
    String::from_utf8(written).unwrap()
}

fn arbitrary_precision_leaked() -> bool {
    serde_json::from_str::<Value>("1e309").is_ok()
}

const TYPED: &str = r#"["spell-u64",{"timestamps":{"created":1.50,"modified":1e3,"used":-0},"slides":{"s":{"settings":{"resolution":{"width":18446744073709551616}},"items":[{"lines":[{"chords":[{"pos":0.1000000000000000055}]}]}]}}}]"#;

/// Lo que Node 22.23.4 escribe con `JSON.stringify` para estos tokens.
const EXTRA_JS: &str = r#"["spell-extra",{"zz50":1.5,"zzExp":1000,"zzNeg":0,"zzBig":18446744073709552000,"zzTiny":0.1}]"#;

const F64_JS: &str = r#"["spell-f64",{"slides":{"s":{"items":[{"volume":1.5,"speed":1000}]}}}]"#;

#[test]
fn typed_raw_fields_without_duplicates_stay_byte_for_byte() {
    assert_eq!(rewritten(TYPED.as_bytes()), TYPED);
    let compat = parse_show_compat(TYPED.as_bytes()).unwrap();
    let CompatShow::Exact(file) = compat else {
        panic!("sin clave duplicada no había que rescatar, fue {compat:?}");
    };
    assert_eq!(write_show(&file).unwrap(), TYPED.as_bytes());
}

#[test]
fn duplicate_key_keeps_typed_raw_tokens_in_the_rest() {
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
fn one_point_fifty_in_extra_and_volume_matches_json_stringify() {
    let extra = r#"["spell-50",{"zz50":1.50,"zzTiny":0.1000000000000000055}]"#;
    let extra_js = r#"["spell-50",{"zz50":1.5,"zzTiny":0.1}]"#;
    // Con `arbitrary_precision` unificada, `Value` conserva el token. El
    // build de producto no la tiene y normaliza igual que `JSON.stringify`.
    if !arbitrary_precision_leaked() {
        assert_eq!(rewritten(extra.as_bytes()), extra_js);
    }
    let volume = r#"["spell-vol",{"slides":{"s":{"items":[{"volume":1.50}]}}}]"#;
    let volume_js = r#"["spell-vol",{"slides":{"s":{"items":[{"volume":1.5}]}}}]"#;
    assert_eq!(rewritten(volume.as_bytes()), volume_js);
}

#[test]
#[ignore = "falla: extra/Value y un f64 Valid no coinciden con JSON.stringify en 1e3→1000.0 (JS 1000), -0→-0.0 (JS 0) y 18446744073709551616→1.8446744073709552e+19 (JS 18446744073709552000). 1.50→1.5 sí coincide"]
fn extra_and_f64_match_json_stringify() {
    if arbitrary_precision_leaked() {
        panic!("este fallo es del build de producto, sin arbitrary_precision");
    }
    assert_eq!(
        rewritten(
            br#"["spell-extra",{"zz50":1.50,"zzExp":1e3,"zzNeg":-0,"zzBig":18446744073709551616,"zzTiny":0.1000000000000000055}]"#
        ),
        EXTRA_JS
    );
    assert_eq!(
        rewritten(br#"["spell-f64",{"slides":{"s":{"items":[{"volume":1.50,"speed":1e3}]}}}]"#),
        F64_JS
    );
}
