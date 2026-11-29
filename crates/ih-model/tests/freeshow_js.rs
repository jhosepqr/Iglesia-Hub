//! Qué hace Rust al leer y reescribir, contra `JSON.parse` + `JSON.stringify`.
//!
//! `saveShow` (`src/electron/data/save.ts`) escribe `JSON.stringify([id, value])`,
//! sin espacios. Los strings `js` de esta tabla salieron de Node 22.23.4 con
//! esa misma llamada. No es un oráculo en CI: el resultado quedó fijo acá.
//!
//! Los golden de §16 no son un `.show` exportado por la app. ARCHITECTURE §16
//! dice que en el repo no hay shows de un usuario. `show-empty` replica
//! `ShowObj` (`src/frontend/classes/Show.ts`) con id y `created` fijos.
//! `show-welcome` replica `createDefaultShow` (`src/frontend/utils/createData.ts`):
//! `translateText("example.welcome")` es "Welcome" y `example.welcome!` queda
//! "Welcome!" porque el `!` no entra en la clave del diccionario. El resto es
//! texto inventado. Todos terminan en `\n`; `JSON.stringify` no lo pone.

#[allow(dead_code)]
mod common;

use common::fixture;
use ih_model::{CompatShow, CompatWarning, parse_show, parse_show_compat, semantic_eq, write_show};
use serde_json::{Number, Value};

fn rewrite(bytes: &[u8]) -> String {
    let owned = bytes.to_vec();
    let file = parse_show(bytes).unwrap_or_else(|error| panic!("parse: {error}"));
    assert_eq!(bytes, owned.as_slice(), "el parser no toca el buffer");
    let written = write_show(&file).unwrap_or_else(|error| panic!("write: {error}"));
    let again = parse_show(&written).unwrap_or_else(|error| panic!("reparse: {error}"));
    let left = serde_json::to_value(&file).unwrap();
    let right = serde_json::to_value(&again).unwrap();
    assert!(semantic_eq(&left, &right), "el roundtrip no es semantic_eq");
    let second = write_show(&again).unwrap();
    assert_eq!(written, second, "escribir lo ya reescrito cambió los bytes");
    String::from_utf8(written).unwrap()
}

fn values_match(label: &str, rust: &str, js: &str) {
    let rust_value: Value = serde_json::from_str(rust).unwrap();
    let js_value: Value = serde_json::from_str(js).unwrap();
    assert!(
        semantic_eq(&rust_value, &js_value),
        "{label}\nRust {rust}\nJS   {js}"
    );
}

/// Igual que en `numbers.rs`: el build `--workspace` unifica la feature.
fn arbitrary_precision_leaked() -> bool {
    serde_json::from_str::<Value>("1e309").is_ok()
}

fn js_fixture(name: &str) -> Vec<u8> {
    let bytes = fixture(name);
    let bytes = bytes
        .strip_prefix(b"\xEF\xBB\xBF")
        .unwrap_or(bytes.as_slice());
    // En Windows el checkout puede dejar `\r\n`. `JSON.stringify` no lo pone.
    let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    bytes.strip_suffix(b"\r").unwrap_or(bytes).to_vec()
}

#[test]
fn golden_bytes_match_json_stringify_when_key_order_already_matches() {
    // Sin `quickAccess` (que el struct declara antes que `settings`) y sin
    // un `Item` con `style` antes que `lines`. El `\n` final del fixture no
    // lo escribe ni Rust ni `JSON.stringify`.
    for name in ["show-missing.show", "show-unicode.show", "show-bom.show"] {
        let js = js_fixture(name);
        let rust = rewrite(&fixture(name));
        assert_eq!(
            rust.as_bytes(),
            js.as_slice(),
            "{name}\nRust {rust}\nJS   {}",
            String::from_utf8_lossy(&js)
        );
    }
}

#[test]
fn golden_reorder_keeps_semantic_eq_with_json_stringify() {
    // `quickAccess` sale antes que `settings`. `lines` sale antes que
    // `style`. `extra` sale al final. FreeShow conserva el orden en que
    // armó el objeto. El valor es el mismo.
    for name in [
        "show-empty.show",
        "show-welcome.show",
        "show-song.show",
        "show-unknown.show",
    ] {
        let js = js_fixture(name);
        let rust = rewrite(&fixture(name));
        assert_ne!(
            rust.as_bytes(),
            js.as_slice(),
            "{name} no tenía que coincidir byte a byte"
        );
        values_match(name, &rust, &String::from_utf8(js).unwrap());
    }
}

#[test]
fn representative_shapes_match_json_stringify_by_value() {
    // Casos armados como los escribe FreeShow: Unicode, CRLF de whitespace,
    // CRLF adentro de un string, null, arrays vacíos, clave desconocida,
    // orden de claves, path de Windows.
    let cases = [
        (
            "crlf-whitespace",
            "[\r\n\"id\",\r\n{\"name\":\"con crlf\",\"notes\":\"linea\"}\r\n]",
            "[\"id\",{\"name\":\"con crlf\",\"notes\":\"linea\"}]",
            true,
        ),
        (
            "crlf-en-string",
            "[\"id\",{\"name\":\"a\\r\\nb\",\"slides\":{\"s\":{\"notes\":\"x\\r\\ny\"}}}]",
            "[\"id\",{\"name\":\"a\\r\\nb\",\"slides\":{\"s\":{\"notes\":\"x\\r\\ny\"}}}]",
            true,
        ),
        (
            "unicode",
            "[\"id\",{\"name\":\"Ñandú 🎶\",\"slides\":{\"s\":{\"notes\":\"שלום\",\"items\":[{\"lines\":[{\"text\":[{\"value\":\"á hora\"}]}]}]}}}]",
            "[\"id\",{\"name\":\"Ñandú 🎶\",\"slides\":{\"s\":{\"notes\":\"שלום\",\"items\":[{\"lines\":[{\"text\":[{\"value\":\"á hora\"}]}]}]}}}]",
            true,
        ),
        (
            "null-y-array-vacio",
            "[\"id\",{\"slides\":{\"s\":{\"group\":null,\"color\":null,\"notes\":\"\",\"items\":[]}}}]",
            "[\"id\",{\"slides\":{\"s\":{\"group\":null,\"color\":null,\"notes\":\"\",\"items\":[]}}}]",
            true,
        ),
        (
            "clave-desconocida-auto",
            "[\"id\",{\"slides\":{\"s\":{\"items\":[{\"style\":\"top:0px;\",\"align\":\"\",\"auto\":true,\"lines\":[]}]}}}]",
            "[\"id\",{\"slides\":{\"s\":{\"items\":[{\"style\":\"top:0px;\",\"align\":\"\",\"auto\":true,\"lines\":[]}]}}}]",
            false,
        ),
        (
            "orden-de-claves",
            "[\"id\",{\"b\":1,\"a\":2,\"name\":\"z\"}]",
            "[\"id\",{\"b\":1,\"a\":2,\"name\":\"z\"}]",
            false,
        ),
        (
            "layout-vacio",
            "[\"id\",{\"category\":null,\"meta\":{},\"slides\":{},\"layouts\":{\"L\":{\"slides\":[],\"notes\":\"\"}},\"media\":{},\"itemsHole\":[]}]",
            "[\"id\",{\"category\":null,\"meta\":{},\"slides\":{},\"layouts\":{\"L\":{\"slides\":[],\"notes\":\"\"}},\"media\":{},\"itemsHole\":[]}]",
            false,
        ),
        (
            "path-windows",
            "[\"id\",{\"media\":{\"loop\":{\"path\":\"C:\\\\Iglesia\\\\niños\\\\loop.mp4\",\"type\":\"video\"}}}]",
            "[\"id\",{\"media\":{\"loop\":{\"path\":\"C:\\\\Iglesia\\\\niños\\\\loop.mp4\",\"type\":\"video\"}}}]",
            true,
        ),
        (
            "separador-de-linea-u2028",
            "[\"id\",{\"name\":\"linea\u{2028}sep\"}]",
            "[\"id\",{\"name\":\"linea\u{2028}sep\"}]",
            true,
        ),
    ];

    for (label, input, js, same_bytes) in cases {
        let rust = rewrite(input.as_bytes());
        values_match(label, &rust, js);
        if same_bytes {
            assert_eq!(rust, js, "{label}");
        } else {
            assert_ne!(rust, js, "{label} tenía que reordenar claves");
        }
    }
}

#[test]
fn u64_odd_tokens_differ_in_spelling_and_match_by_value() {
    // Node reescribe `1e3` → `1000`, `-0` → `0`, `1.50` → `1.5` y
    // `18446744073709551616` → `18446744073709552000` (el mismo f64).
    // Rust conserva el token. Los dos JSON son `semantic_eq`.
    let input = r#"["id",{"timestamps":{"created":1.5,"modified":-1,"used":1e3},"slides":{"s":{"settings":{"resolution":{"width":-0,"height":18446744073709551616}},"items":[{"lines":[{"chords":[{"pos":1.50}]}]}]}}}]"#;
    let js = r#"["id",{"timestamps":{"created":1.5,"modified":-1,"used":1000},"slides":{"s":{"settings":{"resolution":{"width":0,"height":18446744073709552000}},"items":[{"lines":[{"chords":[{"pos":1.5}]}]}]}}}]"#;
    let rust = rewrite(input.as_bytes());
    assert_ne!(rust, js);
    // Con la feature unificada, `-0` y `0` dejan de ser `semantic_eq`
    // y el documento entero tampoco. El contrato vale en el build de producto.
    if !arbitrary_precision_leaked() {
        values_match("tokens-raros", &rust, js);
    }
    assert!(rust.contains("\"used\":1e3"), "{rust}");
    assert!(rust.contains("\"width\":-0"), "{rust}");
    assert!(rust.contains("\"pos\":1.50"), "{rust}");
    assert!(rust.contains("\"height\":18446744073709551616"), "{rust}");
}

#[test]
fn f64_fields_match_json_stringify() {
    // `volume` y `speed` son `f64`. `JSON.stringify(1)` es `1`, no `1.0`.
    let input = r#"["id",{"slides":{"s":{"items":[{"volume":1,"speed":2}]}}}]"#;
    let js = r#"["id",{"slides":{"s":{"items":[{"volume":1,"speed":2}]}}}]"#;
    let rust = rewrite(input.as_bytes());
    assert_eq!(rust, js);
    values_match("volume-entero", &rust, js);
}

#[test]
fn integer_above_mantissa_in_extra_matches_json_stringify_and_u64_stays_exact() {
    // Medido en Node: `JSON.stringify(JSON.parse("9007199254740993"))` es
    // `9007199254740992`. El entero entró en `u64`, así que `extra` y el
    // campo tipado salen con `to_string()`, no con esa grafía. JS también lo
    // escribe como entero, así que los dos documentos no son `semantic_eq`:
    // son enteros distintos. El cruce u64/f64, aparte, sí los considera el
    // mismo número.
    let input =
        r#"["id",{"futureField":9007199254740993,"timestamps":{"created":9007199254740993}}]"#;
    let js = r#"["id",{"futureField":9007199254740992,"timestamps":{"created":9007199254740992}}]"#;
    let rust = rewrite(input.as_bytes());
    assert!(rust.contains("\"created\":9007199254740993"), "{rust}");
    assert!(rust.contains("\"futureField\":9007199254740993"), "{rust}");
    assert_ne!(rust, js);
    let rust_value: Value = serde_json::from_str(&rust).unwrap();
    let js_value: Value = serde_json::from_str(js).unwrap();
    assert!(!semantic_eq(&rust_value, &js_value));
    let exact = Value::Number(Number::from(9_007_199_254_740_993_u64));
    let rounded = Value::Number(Number::from_f64(9_007_199_254_740_993_f64).unwrap());
    assert!(semantic_eq(&exact, &rounded));
}

#[test]
fn u64_max_is_exact_and_javascript_spells_the_same_f64() {
    // `u64::MAX` entra en `Valid` y se reescribe con todos los dígitos.
    // Node emite `18446744073709552000`, que es el mismo f64 (2^64).
    let input = r#"["id",{"timestamps":{"created":18446744073709551615}}]"#;
    let js = r#"["id",{"timestamps":{"created":18446744073709552000}}]"#;
    let rust = rewrite(input.as_bytes());
    assert!(rust.contains("18446744073709551615"), "{rust}");
    assert!(!rust.contains("18446744073709552000"), "{rust}");
    // El token de JS no tiene punto, así que con `arbitrary_precision` no es
    // `f64` y `semantic_eq` no cruza los dos enteros. Sin la feature, sí.
    if !arbitrary_precision_leaked() {
        values_match("u64-max", &rust, js);
    }
}

/// Casos del review 6100653267. Node 22.23.4 los deja igual con
/// `JSON.stringify`. Desde `4fd4c5d4` Rust también: el show abre y el
/// token vuelve byte a byte. Un `null` en un string, un bool como número
/// y un número adentro de un array de strings entran en el mismo camino.
#[test]
fn reviewer_loose_scalars_match_json_stringify() {
    let cases = [
        ("ccli-year", r#"["id",{"meta":{"CCLI":12345,"year":2020}}]"#),
        ("notes", r#"["id",{"slides":{"s":{"notes":5}}}]"#),
        ("private-string", r#"["id",{"private":"true"}]"#),
        ("private-numero", r#"["id",{"private":1}]"#),
        ("locked-string", r#"["id",{"locked":"false"}]"#),
        ("name", r#"["id",{"name":12}]"#),
        (
            "created-string",
            r#"["id",{"timestamps":{"created":"1700"}}]"#,
        ),
        ("created-bool", r#"["id",{"timestamps":{"created":true}}]"#),
        (
            "volume-string",
            r#"["id",{"slides":{"s":{"items":[{"volume":"1"}]}}}]"#,
        ),
        (
            "width-string",
            r#"["id",{"slides":{"s":{"settings":{"resolution":{"width":"1920"}}}}}]"#,
        ),
        (
            "pos-string",
            r#"["id",{"slides":{"s":{"items":[{"lines":[{"chords":[{"pos":"8"}]}]}]}}}]"#,
        ),
        ("template-bool", r#"["id",{"settings":{"template":false}}]"#),
        ("name-null", r#"["id",{"name":null}]"#),
        ("private-null", r#"["id",{"private":null}]"#),
        ("notes-null", r#"["id",{"slides":{"s":{"notes":null}}}]"#),
        ("tags-numero", r#"["id",{"metadata":{"tags":[1,"a"]}}]"#),
        ("tags-null", r#"["id",{"metadata":{"tags":[null]}}]"#),
        (
            "children-numero",
            r#"["id",{"slides":{"s":{"children":[2]}}}]"#,
        ),
        (
            "bindings-bool",
            r#"["id",{"slides":{"s":{"items":[{"bindings":[true]}]}}}]"#,
        ),
        (
            "overlays-numero",
            r#"["id",{"layouts":{"L":{"overlays":[1]}}}]"#,
        ),
        (
            "cloud-numero",
            r#"["id",{"media":{"m":{"cloud":{"a":1}}}}]"#,
        ),
    ];
    for (label, input) in cases {
        let rust = rewrite(input.as_bytes());
        assert_eq!(rust, input, "{label}");
    }
}

#[test]
fn duplicate_keys_are_rejected_and_javascript_keeps_the_last() {
    // `JSON.stringify` no escribe claves duplicadas. `JSON.parse` se queda
    // con la última. El estricto rechaza el campo repetido. El compat se
    // queda con "segundo", igual que Node.
    let bytes = br#"["id",{"name":"primero","name":"segundo"}]"#;
    let error = parse_show(bytes).unwrap_err();
    let message = error.to_string();
    assert!(message.contains("duplicate field"), "{error:?}");
    let recovered = parse_show_compat(bytes).unwrap();
    let CompatShow::Recovered { file, warning } = recovered else {
        panic!("tenía que rescatar la clave repetida");
    };
    assert_eq!(warning, CompatWarning::DuplicateKeys);
    let rust = String::from_utf8(write_show(&file).unwrap()).unwrap();
    let js = r#"["id",{"name":"segundo"}]"#;
    assert_eq!(rust, js);
}

#[test]
fn number_past_f64_range_is_an_error() {
    // `JSON.parse("1e309")` en Node es Infinity y `JSON.stringify` lo vuelve
    // `null`. FreeShow no escribe ese token: un número infinito ya salió null.
    // M11: un ratio `1e309` es error. Node lo lee como Infinity y
    // `JSON.stringify` lo vuelve `null`. FreeShow no escribe ese token.
    let bytes = br#"["id",{"slides":{"s":{"items":[{"volume":1e309}]}}}]"#;
    let owned = *bytes;
    let error = parse_show(bytes).unwrap_err();
    assert!(
        matches!(
            error,
            ih_model::ParseError::Shape { .. } | ih_model::ParseError::Syntax { .. }
        ),
        "{error:?}"
    );
    assert_eq!(bytes, &owned);
}

#[test]
fn compat_cut_matches_parsejson_recovery() {
    let truncated = fixture("show-truncated.show");
    let recovered = parse_show_compat(&truncated).unwrap();
    let CompatShow::Recovered { file, .. } = recovered else {
        panic!("tenía que rescatar");
    };
    let rust = String::from_utf8(write_show(&file).unwrap()).unwrap();
    let js = r#"["trunc-1",{"name":"cortado","meta":{}}]"#;
    values_match("truncado", &rust, js);
    assert_eq!(rust, js);
}

#[test]
fn bare_object_is_rejected_and_javascript_parses_it() {
    // `parseShow` castea el `JSON.parse`. Un objeto suelto no es tupla y el
    // show se descarta. Rust lo rechaza, como pide el doc. No es un `.show`.
    let object = fixture("show-not-tuple.json");
    let error = parse_show(&object).unwrap_err();
    assert!(
        matches!(error, ih_model::ParseError::NotTuple { .. }),
        "{error:?}"
    );
}

/// `new ShowObj(..., false)` deja `settings.template` en boolean `false` y
/// `saveShow` lo escribe así. Pasa en el slideshow (`menuClick.ts`), el
/// import de ProPresenter, PowerPoint, imagen, calendario, interaction y
/// Canva. `Lenient<String>` lo guarda en `Raw` y lo reescribe igual.
#[test]
fn showobj_template_false_roundtrips() {
    let input = r#"["slide-show",{"name":"Slideshow","private":false,"category":"presentation","settings":{"activeLayout":"layout-1","template":false},"timestamps":{"created":1700000000000,"modified":null,"used":null},"quickAccess":{},"meta":{},"slides":{},"layouts":{"layout-1":{"name":"Default","notes":"","slides":[]}},"media":{}}]"#;
    let rust = rewrite(input.as_bytes());
    assert!(rust.contains("\"template\":false"), "{rust}");
    values_match("template-false", &rust, input);
}

/// `initializeMetadata` y `CCLI: song.ccli || ""` no fuerzan string. Un número
/// (songNumber de un JSON de ProPresenter, o un entero que better-sqlite3
/// devuelva) queda número en el `.show`. `Lenient<String>` lo conserva.
#[test]
fn meta_numeric_ccli_roundtrips() {
    let input = r#"["openlp-1",{"name":"Canto","origin":"openlyrics","meta":{"title":"Canto","author":"","artist":"","CCLI":7654321,"year":2020,"copyright":""}}]"#;
    let rust = rewrite(input.as_bytes());
    assert!(rust.contains("\"CCLI\":7654321"), "{rust}");
    assert!(rust.contains("\"year\":2020"), "{rust}");
    assert!(!rust.contains("\"CCLI\":\"7654321\""), "{rust}");
    values_match("ccli-numero", &rust, input);
}
