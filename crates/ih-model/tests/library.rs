//! Golden de la biblioteca (§16) y tipos sueltos.
//!
//! Texto inventado para el test. Sin letras publicadas ni biblias con copyright.

use ih_model::{
    BibleFile, DiagnosticKind, JsonValue, Lenient, ParseError, Parsed, Presence, parse_bible,
    parse_events, parse_overlays, parse_projects, parse_settings, parse_show, parse_stage,
    parse_synced_settings, parse_templates, parse_themes, semantic_eq, write_bible, write_events,
    write_overlays, write_projects, write_settings, write_stage, write_synced_settings,
    write_templates, write_themes,
};
use serde_json::Value;
use std::path::Path;

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn json_of(bytes: &[u8]) -> Value {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    serde_json::from_slice(bytes).unwrap_or_else(|error| panic!("json: {error}"))
}

fn round_trip<T, P, W>(bytes: &[u8], parse: P, write: W) -> (T, String)
where
    P: Fn(&[u8]) -> Result<Parsed<T>, ParseError>,
    W: Fn(&T) -> Result<Vec<u8>, ParseError>,
{
    let parsed = parse(bytes).unwrap_or_else(|error| panic!("parse: {error}"));
    assert!(
        parsed.diagnostics.is_empty(),
        "el golden no degrada: {:?}",
        parsed.diagnostics
    );
    let written = write(&parsed.value).unwrap_or_else(|error| panic!("write: {error}"));
    assert!(
        !written.starts_with(&[0xEF, 0xBB, 0xBF]),
        "el writer no tiene que emitir BOM"
    );
    let text = String::from_utf8(written.clone()).unwrap();
    assert!(
        semantic_eq(&json_of(bytes), &json_of(&written)),
        "original vs escrito\n{text}"
    );
    let again = parse(&written).unwrap_or_else(|error| panic!("reparse: {error}"));
    assert!(
        again.diagnostics.is_empty(),
        "reparse degrada: {:?}",
        again.diagnostics
    );
    let again_written = write(&again.value).unwrap();
    assert!(
        semantic_eq(&json_of(&written), &json_of(&again_written)),
        "parse(serialize(parse)) no cierra"
    );
    (parsed.value, text)
}

fn valor<T>(result: Result<Parsed<T>, ParseError>) -> T {
    result.unwrap_or_else(|error| panic!("{error}")).value
}

fn lista(value: &JsonValue) -> &[JsonValue] {
    match value {
        JsonValue::Array(items) => items,
        other => panic!("se esperaba un array, llegó {other:?}"),
    }
}

fn objeto<'a>(value: &'a JsonValue, key: &str) -> &'a JsonValue {
    value
        .get(key)
        .unwrap_or_else(|| panic!("falta {key} en {value:?}"))
}

fn assert_exact(text: &str, fragment: &str) {
    assert!(text.contains(fragment), "{text}");
    let with_dot = format!("{fragment}.0");
    assert!(!text.contains(&with_dot), "{text}");
}

#[test]
fn golden_biblia_mini() {
    let (file, text) = round_trip(&fixture("bible-mini.fsb"), parse_bible, write_bible);
    let BibleFile::Envelope {
        id,
        bible,
        extra_elements,
    } = file
    else {
        panic!("el .fsb de fábrica es una tupla");
    };
    assert_eq!(id.as_valid().map(String::as_str), Some("biblia-prueba"));
    assert_eq!(extra_elements.len(), 1);
    assert_eq!(extra_elements[0].as_str(), Some("sobra"));
    let bible = bible.as_valid().unwrap();
    assert_eq!(
        bible.name.typed().map(String::as_str),
        Some("Texto de prueba")
    );
    assert_eq!(
        bible
            .metadata
            .typed()
            .unwrap()
            .get("language")
            .and_then(Lenient::as_valid)
            .map(String::as_str),
        Some("es")
    );
    assert_eq!(bible.extra["futureField"], "queda");
    assert_eq!(bible.extra["big"].as_u64(), Some(9_007_199_254_740_993));
    let book = bible.books.typed().unwrap()[0].as_valid().unwrap();
    assert_eq!(book.number.typed(), Some(&1));
    assert_eq!(
        book.custom_name.typed().map(String::as_str),
        Some("Libro de prueba")
    );
    let verses = book.chapters.typed().unwrap()[0]
        .as_valid()
        .unwrap()
        .verses
        .typed()
        .unwrap();
    assert_eq!(verses.len(), 2);
    let first = verses[0].as_valid().unwrap();
    assert_eq!(
        first.value.typed().map(String::as_str),
        Some("texto viejo, anterior a 1.3.0")
    );
    assert!(!first.extra.contains_key("value"));
    let second = verses[1].as_valid().unwrap();
    assert_eq!(second.extra["futureField"], "queda");
    assert_eq!(second.value, Presence::Absent);
    assert_exact(&text, "\"number\":1");
    assert_exact(&text, "9007199254740993");
    assert!(!text.contains("9007199254740992"), "{text}");
    assert!(text.starts_with('['), "{text}");
}

#[test]
fn fsb_objeto_suelto_se_lee() {
    let (file, text) = round_trip(&fixture("bible-bare.json"), parse_bible, write_bible);
    assert!(matches!(file, BibleFile::Bare(_)));
    assert!(file.id().is_none());
    let bible = file.bible().as_valid().unwrap();
    assert_eq!(bible.books.typed().unwrap().len(), 1);
    assert_eq!(bible.extra["futureField"], "queda");
    assert!(text.starts_with('{'), "{text}");
    assert!(!text.starts_with('['), "{text}");
}

#[test]
fn biblia_con_bom_se_lee_y_no_se_escribe() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend(fixture("bible-bare.json"));
    let (_, text) = round_trip(&bytes, parse_bible, write_bible);
    assert!(!text.as_bytes().starts_with(&[0xEF, 0xBB, 0xBF]));
}

#[test]
fn biblia_vacia_o_truncada_o_utf16() {
    assert!(matches!(
        parse_bible(b"").unwrap_err(),
        ParseError::Empty { .. }
    ));
    assert!(matches!(
        parse_bible(b" \n\t").unwrap_err(),
        ParseError::Empty { .. }
    ));
    assert!(matches!(
        parse_bible(br#"{"name":"#).unwrap_err(),
        ParseError::Syntax { .. }
    ));
    assert!(matches!(
        parse_bible(&[0xFF, 0xFE, b'{', 0x00]).unwrap_err(),
        ParseError::Encoding { .. }
    ));
    assert!(matches!(
        parse_bible(br#"{"name":"\uD800"}"#).unwrap_err(),
        ParseError::Encoding { .. }
    ));
    assert!(matches!(
        parse_bible(b"1").unwrap_err(),
        ParseError::Shape { .. }
    ));
}

#[test]
fn biblia_clave_ausente_no_se_inventa() {
    let (_, text) = round_trip(&fixture("bible-bare.json"), parse_bible, write_bible);
    let value = json_of(text.as_bytes());
    let bible = value.as_object().unwrap();
    assert!(!bible.contains_key("id"));
    assert!(!bible.contains_key("customName"));
    let verse = &bible["books"][0]["chapters"][0]["verses"][0];
    assert!(verse.get("value").is_none(), "{verse}");
}

#[test]
fn biblia_numero_fraccionario_no_tira_el_archivo() {
    let parsed =
        parse_bible(br#"{"name":"Prueba","books":[{"number":1.5,"name":"Uno","chapters":[]}]}"#)
            .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        parsed.diagnostics.iter().any(|note| {
            note.path == "books[0].number" && note.kind == DiagnosticKind::RawFallback
        }),
        "{:?}",
        parsed.diagnostics
    );
    let file = parsed.value;
    let bible = file.bible().as_valid().unwrap();
    assert_eq!(bible.name.typed().map(String::as_str), Some("Prueba"));
    let book = bible.books.typed().unwrap()[0].as_valid().unwrap();
    assert_eq!(book.number.raw_json(), Some("1.5"));
    assert!(book.number.typed().is_none());
    let text = String::from_utf8(write_bible(&file).unwrap()).unwrap();
    assert!(text.contains("\"number\":1.5"), "{text}");
    assert!(!text.contains("\"number\":1,"), "{text}");
    assert!(!text.contains("\"number\":1}"), "{text}");

    let odd = valor(parse_bible(
        br#"{"name":"Prueba","books":[{"number":1.50}]}"#,
    ));
    let number = odd.bible().as_valid().unwrap().books.typed().unwrap()[0]
        .as_valid()
        .unwrap()
        .number
        .raw_json();
    assert_eq!(number, Some("1.50"));
    let odd_text = String::from_utf8(write_bible(&odd).unwrap()).unwrap();
    assert!(odd_text.contains("1.50"), "{odd_text}");
}

#[test]
fn biblia_numero_negativo_no_tira_el_archivo() {
    let file = valor(parse_bible(br#"{"books":[{"number":-1,"name":"Uno"}]}"#));
    let book = file.bible().as_valid().unwrap().books.typed().unwrap()[0]
        .as_valid()
        .unwrap();
    assert_eq!(book.number.raw_json(), Some("-1"));
    assert_eq!(book.name.typed().map(String::as_str), Some("Uno"));
    let text = String::from_utf8(write_bible(&file).unwrap()).unwrap();
    assert!(text.contains("\"number\":-1"), "{text}");
}

#[test]
fn biblia_nombre_numerico_no_tira_el_archivo() {
    let parsed = parse_bible(br#"{"name":1,"books":[]}"#).unwrap();
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|note| { note.path == "name" && note.kind == DiagnosticKind::TypeMismatch }),
        "{:?}",
        parsed.diagnostics
    );
    let file = parsed.value;
    let bible = file.bible().as_valid().unwrap();
    assert_eq!(bible.name.raw_json(), Some("1"));
    assert_eq!(bible.books.typed().map(Vec::len), Some(0));
    let text = String::from_utf8(write_bible(&file).unwrap()).unwrap();
    assert!(text.contains("\"name\":1"), "{text}");
}

#[test]
fn biblia_libro_suelto_no_tira_el_resto() {
    let parsed = parse_bible(
        br#"{"name":"Prueba","books":[{"number":1,"name":"Uno","chapters":[]},"no-es-libro"]}"#,
    )
    .unwrap();
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|note| { note.path == "books[1]" && note.kind == DiagnosticKind::TypeMismatch }),
        "{:?}",
        parsed.diagnostics
    );
    let file = parsed.value;
    let books = file.bible().as_valid().unwrap().books.typed().unwrap();
    assert_eq!(
        books[0]
            .as_valid()
            .unwrap()
            .name
            .typed()
            .map(String::as_str),
        Some("Uno")
    );
    assert_eq!(books[1].raw_json(), Some("\"no-es-libro\""));
}

#[test]
fn golden_proyectos() {
    let (file, text) = round_trip(&fixture("projects.json"), parse_projects, write_projects);
    let project = file.projects.typed().unwrap()["domingo"]
        .as_valid()
        .unwrap();
    assert_eq!(project.name.typed().map(String::as_str), Some("Domingo"));
    assert_eq!(project.created.typed(), Some(&1_700_000_000_000));
    assert_eq!(project.modified, Presence::Null);
    assert_eq!(project.deleted.typed(), Some(&false));
    assert_eq!(project.notes, Presence::Absent);
    assert_eq!(
        project.parent.typed().map(String::as_str),
        Some("folder-2026")
    );
    assert_eq!(project.extra["futureField"], "queda");
    let shows = project.shows.typed().unwrap();
    assert_eq!(
        shows[0]
            .as_valid()
            .unwrap()
            .kind
            .typed()
            .map(String::as_str),
        Some("show")
    );
    assert_eq!(
        shows[1].as_valid().unwrap().id.typed().map(String::as_str),
        Some("\\\\servidor\\media\\a.mp4")
    );
    assert_eq!(
        shows[2].as_valid().unwrap().id.typed().map(String::as_str),
        Some("C:\\Iglesia\\niños\\loop.mp4")
    );
    let folder = file.folders.typed().unwrap()["folder-2026"]
        .as_valid()
        .unwrap();
    assert_eq!(folder.parent.typed().map(String::as_str), Some(""));
    assert_eq!(folder.kind.typed().map(String::as_str), Some("folder"));
    assert!(file.project_templates.typed().unwrap().is_empty());
    assert_eq!(file.extra["big"].as_u64(), Some(9_007_199_254_740_993));
    assert_exact(&text, "\"created\":1700000000000");
    assert_exact(&text, "9007199254740993");
    assert!(text.contains("\"modified\":null"), "{text}");
    assert!(text.contains("\"deleted\":false"), "{text}");
    assert!(text.contains("\"projectTemplates\":{}"), "{text}");
    // El valor es `\\servidor\media\a.mp4`. En el JSON compacto cada
    // barra invertida se escribe duplicada.
    assert!(text.contains(r#"\\\\servidor\\media\\a.mp4"#), "{text}");
    assert!(text.contains(r#"C:\\Iglesia\\niños\\loop.mp4"#), "{text}");
    let domingo = json_of(text.as_bytes())["projects"]["domingo"].clone();
    assert!(domingo.get("notes").is_none(), "{domingo}");
    assert!(domingo.get("used").is_none(), "{domingo}");
}

#[test]
fn proyecto_created_fraccionario_no_tira_el_archivo() {
    let file = valor(parse_projects(
        br#"{"projects":{"p":{"name":"Domingo","created":1.5,"parent":"","shows":[]}}}"#,
    ));
    let project = file.projects.typed().unwrap()["p"].as_valid().unwrap();
    assert_eq!(project.created.raw_json(), Some("1.5"));
    assert_eq!(project.name.typed().map(String::as_str), Some("Domingo"));
    let text = String::from_utf8(write_projects(&file).unwrap()).unwrap();
    assert!(text.contains("\"created\":1.5"), "{text}");
}

#[test]
fn proyecto_created_string_no_tira_el_archivo() {
    let file = valor(parse_projects(
        br#"{"projects":{"p":{"created":"ayer","shows":[{"id":1}]}}}"#,
    ));
    let project = file.projects.typed().unwrap()["p"].as_valid().unwrap();
    assert_eq!(project.created.raw_json(), Some("\"ayer\""));
    let item = &project.shows.typed().unwrap()[0];
    assert_eq!(item.as_valid().unwrap().id.raw_json(), Some("1"));
}

#[test]
fn golden_settings_y_salidas() {
    let (settings, text) = round_trip(
        &fixture("settings-outputs.json"),
        parse_settings,
        write_settings,
    );
    let outputs = settings.outputs.typed().unwrap();
    let principal = outputs["principal"].as_valid().unwrap();
    let bounds = principal.bounds.typed().unwrap();
    assert_eq!(bounds.x.typed(), Some(&-1920));
    assert_eq!(bounds.y.typed(), Some(&0));
    assert_eq!(bounds.width.typed(), Some(&1920));
    assert_eq!(bounds.height.typed(), Some(&1080));
    assert_eq!(principal.screen, Presence::Null);
    assert_eq!(principal.bounds_locked, Presence::Absent);
    let blending = principal.blending.typed().unwrap();
    assert_eq!(blending.left.as_ref().unwrap().as_u64(), Some(0));
    assert_eq!(blending.right.as_ref().unwrap().as_u64(), Some(10));
    assert_eq!(blending.rotate.as_ref().unwrap().as_u64(), Some(90));
    assert_eq!(blending.opacity.as_ref().unwrap().as_u64(), Some(50));
    assert_eq!(blending.offset.as_ref().unwrap().as_i64(), Some(-10));
    assert_eq!(blending.centered.typed(), Some(&false));
    assert!(matches!(
        principal.show.as_ref(),
        Some(JsonValue::Object(map)) if map.is_empty()
    ));
    let escenario = outputs["escenario"].as_valid().unwrap();
    assert_eq!(escenario.enabled.typed(), Some(&false));
    assert_eq!(escenario.bounds_locked.typed(), Some(&true));
    assert_eq!(
        escenario.screen.typed().map(String::as_str),
        Some("monitor-2")
    );
    assert_eq!(settings.language, Presence::Null);
    assert_eq!(settings.active_project, Presence::Absent);
    assert_eq!(settings.ports.typed().unwrap().remote.typed(), Some(&5510));
    assert_eq!(settings.ports.typed().unwrap().stage.typed(), Some(&5511));
    assert_eq!(
        settings.extra["futureField"].as_u64(),
        Some(9_007_199_254_740_993)
    );
    assert_exact(&text, "\"x\":-1920");
    assert_exact(&text, "\"width\":1920");
    assert_exact(&text, "\"remote\":5510");
    assert_exact(&text, "9007199254740993");
    assert_exact(&text, "\"opacity\":50");
    assert_exact(&text, "\"rotate\":90");
    assert_exact(&text, "\"offset\":-10");
    assert_exact(&text, "\"left\":0");
    assert_exact(&text, "\"right\":10");
    assert!(text.contains("\"centered\":false"), "{text}");
    assert!(text.contains("\"screen\":null"), "{text}");
    assert!(text.contains("\"language\":null"), "{text}");
    assert!(text.contains("\"enabled\":false"), "{text}");
    assert!(text.contains("\"boundsLocked\":true"), "{text}");
    assert!(text.contains("\"show\":{}"), "{text}");
    let root = json_of(text.as_bytes());
    assert!(root.get("activeProject").is_none(), "{text}");
    assert!(root.get("initialized").is_none(), "{text}");
}

#[test]
fn salida_bounds_string_no_tira_el_archivo() {
    let settings = valor(parse_settings(
        br#"{"outputs":{"p":{"name":"Principal","enabled":true,"bounds":{"x":"-1920","y":0,"width":1920,"height":1080}}}}"#,
    ));
    let bounds = settings.outputs.typed().unwrap()["p"]
        .as_valid()
        .unwrap()
        .bounds
        .typed()
        .unwrap();
    assert_eq!(bounds.x.raw_json(), Some("\"-1920\""));
    assert_eq!(bounds.y.typed(), Some(&0));
    assert_eq!(
        settings.outputs.typed().unwrap()["p"]
            .as_valid()
            .unwrap()
            .name
            .typed()
            .map(String::as_str),
        Some("Principal")
    );
}

#[test]
fn salida_enabled_string_no_tira_el_archivo() {
    let settings = valor(parse_settings(
        br#"{"outputs":{"p":{"enabled":"si","name":"Principal"}}}"#,
    ));
    let output = settings.outputs.typed().unwrap()["p"].as_valid().unwrap();
    assert_eq!(output.enabled.raw_json(), Some("\"si\""));
    assert_eq!(output.name.typed().map(String::as_str), Some("Principal"));
    let text = String::from_utf8(write_settings(&settings).unwrap()).unwrap();
    assert!(text.contains("\"enabled\":\"si\""), "{text}");
}

#[test]
fn settings_puerto_string_no_tira_el_archivo() {
    let settings = valor(parse_settings(
        br#"{"ports":{"remote":"5510","stage":5511}}"#,
    ));
    let ports = settings.ports.typed().unwrap();
    assert_eq!(ports.remote.raw_json(), Some("\"5510\""));
    assert_eq!(ports.stage.typed(), Some(&5511));
}

#[test]
fn golden_settings_synced() {
    let (settings, text) = round_trip(
        &fixture("settings-synced.json"),
        parse_synced_settings,
        write_synced_settings,
    );
    let category = settings.categories.typed().unwrap()["ensayo"]
        .as_valid()
        .unwrap();
    assert_eq!(category.is_default.typed(), Some(&true));
    let scripture = settings.scripture_settings.typed().unwrap();
    assert_eq!(scripture.verses_per_slide.typed(), Some(&3));
    assert_eq!(scripture.show_version.typed(), Some(&false));
    assert_eq!(scripture.extra["futureField"], "queda");
    let group = settings.groups.typed().unwrap()["verso"]
        .as_valid()
        .unwrap();
    assert_eq!(group.shortcut.typed().map(String::as_str), Some("V"));
    assert_eq!(group.is_default.typed(), Some(&true));
    let timer = settings.timers.typed().unwrap()["default"]
        .as_valid()
        .unwrap();
    assert_eq!(timer.start.typed(), Some(&300));
    assert_eq!(timer.end.typed(), Some(&0));
    assert_eq!(timer.kind.typed().map(String::as_str), Some("counter"));
    let variable = settings.variables.typed().unwrap()["contador"]
        .as_valid()
        .unwrap();
    assert_eq!(variable.number.as_ref().unwrap().as_u64(), Some(0));
    assert_exact(&text, "\"versesPerSlide\":3");
    assert_exact(&text, "\"start\":300");
    assert_exact(&text, "\"end\":0");
    assert_exact(&text, "\"number\":0");
    assert!(text.contains("\"showVersion\":false"), "{text}");
    assert!(text.contains("\"default\":true"), "{text}");
    assert!(settings.draw_settings.is_absent());
    let root = json_of(text.as_bytes());
    assert!(root.get("drawSettings").is_none(), "{text}");
}

#[test]
fn golden_escenario() {
    let (file, text) = round_trip(&fixture("stage.json"), parse_stage, write_stage);
    let layout = file.layouts["escenario"].as_valid().unwrap();
    assert_eq!(layout.name.typed().map(String::as_str), Some("Escenario"));
    assert_eq!(layout.modified.typed(), Some(&1_700_000_000_000));
    assert_eq!(layout.password.typed().map(String::as_str), Some("ensayo"));
    assert_eq!(layout.disabled.typed(), Some(&false));
    let settings = layout.settings.typed().unwrap();
    assert_eq!(
        settings.resolution.typed().unwrap().width.typed(),
        Some(&1920)
    );
    let item = layout.items.typed().unwrap()["reloj"].as_valid().unwrap();
    assert_eq!(item.kind.typed().map(String::as_str), Some("clock"));
    assert_eq!(item.slide_offset.typed(), Some(&-1));
    assert_eq!(layout.extra["futureField"], "queda");
    assert_exact(&text, "\"modified\":1700000000000");
    assert_exact(&text, "\"width\":1920");
    assert_exact(&text, "\"slideOffset\":-1");
    assert!(text.contains("\"disabled\":false"), "{text}");
}

#[test]
fn escenario_modified_fraccionario_no_tira_el_archivo() {
    let file = valor(parse_stage(
        br#"{"escenario":{"name":"Escenario","modified":1.5,"items":{}}}"#,
    ));
    let layout = file.layouts["escenario"].as_valid().unwrap();
    assert_eq!(layout.modified.raw_json(), Some("1.5"));
    assert_eq!(layout.name.typed().map(String::as_str), Some("Escenario"));
    let text = String::from_utf8(write_stage(&file).unwrap()).unwrap();
    assert!(text.contains("\"modified\":1.5"), "{text}");
}

#[test]
fn golden_overlays() {
    let (file, text) = round_trip(&fixture("overlays.json"), parse_overlays, write_overlays);
    let overlay = file.overlays["aviso"].as_valid().unwrap();
    assert_eq!(
        overlay.name.typed().map(String::as_str),
        Some("Aviso de ensayo")
    );
    assert_eq!(overlay.locked.typed(), Some(&false));
    assert_eq!(overlay.display_duration.typed(), Some(&8));
    assert_eq!(overlay.extra["futureField"].as_u64(), Some(1));
    let item = &lista(overlay.items.as_ref().unwrap())[0];
    assert_eq!(
        objeto(item, "src").as_str(),
        Some("C:\\Iglesia\\niños\\fondo.png")
    );
    let line = &lista(objeto(item, "lines"))[0];
    let text_run = &lista(objeto(line, "text"))[0];
    assert_eq!(
        objeto(text_run, "value").as_str(),
        Some("Ensayo general a las diez")
    );
    assert_exact(&text, "\"displayDuration\":8");
    assert_exact(&text, "\"futureField\":1");
    assert!(text.contains("\"locked\":false"), "{text}");
    assert!(
        text.contains("C:\\\\Iglesia\\\\niños\\\\fondo.png"),
        "{text}"
    );
}

#[test]
fn overlay_nombre_numerico_no_tira_el_archivo() {
    let file = valor(parse_overlays(
        br#"{"ok":{"name":"Aviso","color":"fff","category":null,"items":[]},"roto":1}"#,
    ));
    assert_eq!(
        file.overlays["ok"]
            .as_valid()
            .unwrap()
            .name
            .typed()
            .map(String::as_str),
        Some("Aviso")
    );
    assert_eq!(
        file.overlays["ok"].as_valid().unwrap().category,
        Presence::Null
    );
    assert_eq!(file.overlays["roto"].raw_json(), Some("1"));
    let text = String::from_utf8(write_overlays(&file).unwrap()).unwrap();
    assert!(text.contains("\"category\":null"), "{text}");
    assert!(text.contains("\"roto\":1"), "{text}");
}

#[test]
fn golden_templates() {
    let (file, text) = round_trip(&fixture("templates.json"), parse_templates, write_templates);
    let template = file.templates["sencilla"].as_valid().unwrap();
    assert_eq!(template.color, Presence::Null);
    assert_eq!(template.is_default.typed(), Some(&false));
    let settings = template.settings.typed().unwrap();
    assert_eq!(settings.mode.typed().map(String::as_str), Some("default"));
    assert_eq!(
        settings.max_lines_per_slide.as_ref().unwrap().as_u64(),
        Some(3)
    );
    assert_eq!(
        settings.break_long_lines.as_ref().unwrap().as_str(),
        Some("auto")
    );
    assert_eq!(
        settings.resolution.typed().unwrap().height.typed(),
        Some(&1080)
    );
    assert_exact(&text, "\"maxLinesPerSlide\":3");
    assert_exact(&text, "\"height\":1080");
    assert!(text.contains("\"color\":null"), "{text}");
    assert!(text.contains("\"isDefault\":false"), "{text}");
    assert!(text.contains("\"breakLongLines\":\"auto\""), "{text}");
}

#[test]
fn template_bool_string_no_tira_el_archivo() {
    let file = valor(parse_templates(
        br#"{"s":{"name":"Sencilla","isDefault":"no","items":[]}}"#,
    ));
    let template = file.templates["s"].as_valid().unwrap();
    assert_eq!(template.is_default.raw_json(), Some("\"no\""));
    assert_eq!(template.name.typed().map(String::as_str), Some("Sencilla"));
    let text = String::from_utf8(write_templates(&file).unwrap()).unwrap();
    assert!(text.contains("\"isDefault\":\"no\""), "{text}");
}

#[test]
fn golden_temas() {
    let (file, text) = round_trip(&fixture("themes.json"), parse_themes, write_themes);
    let theme = file.themes["default"].as_valid().unwrap();
    assert_eq!(theme.is_default.typed(), Some(&true));
    assert_eq!(
        theme.font.typed().unwrap().size.typed().map(String::as_str),
        Some("80px")
    );
    let colors = theme.colors.typed().unwrap();
    assert_eq!(
        colors
            .get("primary")
            .and_then(Lenient::as_valid)
            .and_then(JsonValue::as_str),
        Some("#F0008C")
    );
    assert!(matches!(
        colors.get("secondary").and_then(Lenient::as_valid),
        Some(JsonValue::Value(serde_json::Value::Null))
    ));
    assert_eq!(theme.extra["futureField"], "queda");
    assert!(text.contains("\"default\":true"), "{text}");
    assert!(text.contains("\"secondary\":null"), "{text}");
    assert!(text.contains("\"size\":\"80px\""), "{text}");
}

#[test]
fn tema_nombre_numerico_no_tira_el_archivo() {
    let file = valor(parse_themes(
        br#"{"t":{"name":1,"colors":{"primary":false}}}"#,
    ));
    let theme = file.themes["t"].as_valid().unwrap();
    assert_eq!(theme.name.raw_json(), Some("1"));
    assert_eq!(
        theme.colors.typed().unwrap()["primary"]
            .as_valid()
            .and_then(JsonValue::as_bool),
        Some(false)
    );
    let text = String::from_utf8(write_themes(&file).unwrap()).unwrap();
    assert!(text.contains("\"name\":1"), "{text}");
    assert!(text.contains("\"primary\":false"), "{text}");
}

#[test]
fn golden_eventos() {
    let (file, text) = round_trip(&fixture("events.json"), parse_events, write_events);
    let event = file.events["culto"].as_valid().unwrap();
    assert_eq!(event.kind.typed().map(String::as_str), Some("event"));
    assert_eq!(event.color, Presence::Null);
    assert_eq!(event.repeat.typed(), Some(&false));
    assert_eq!(event.time.typed(), Some(&true));
    assert_eq!(event.extra["futureField"], "queda");
    assert!(text.contains("\"color\":null"), "{text}");
    assert!(text.contains("\"repeat\":false"), "{text}");
    assert!(text.contains("\"time\":true"), "{text}");
    let root = json_of(text.as_bytes());
    assert!(root["culto"].get("location").is_none(), "{text}");
}

#[test]
fn evento_repeat_string_no_tira_el_archivo() {
    let file = valor(parse_events(
        br#"{"culto":{"type":"event","name":"Culto","repeat":"no","from":"2026-11-29","to":"2026-11-29","time":true}}"#,
    ));
    let event = file.events["culto"].as_valid().unwrap();
    assert_eq!(event.repeat.raw_json(), Some("\"no\""));
    assert_eq!(event.name.typed().map(String::as_str), Some("Culto"));
    let text = String::from_utf8(write_events(&file).unwrap()).unwrap();
    assert!(text.contains("\"repeat\":\"no\""), "{text}");
}

#[test]
fn tipos_de_archivo_sin_deny_unknown_fields() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut vistos = 0;
    for entry in std::fs::read_dir(&root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        vistos += 1;
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("deny_unknown_fields"), "{}", path.display());
    }
    assert!(vistos >= 8, "no se leyeron los módulos");
}

#[test]
fn blending_entero_no_gana_punto_cero() {
    let raw = br#"{"outputs":{"p":{"blending":{"left":0,"right":10,"rotate":90,"opacity":50,"centered":false,"offset":-10}}}}"#;
    let settings = valor(parse_settings(raw));
    let text = String::from_utf8(write_settings(&settings).unwrap()).unwrap();
    assert_exact(&text, "\"left\":0");
    assert_exact(&text, "\"right\":10");
    assert_exact(&text, "\"rotate\":90");
    assert_exact(&text, "\"opacity\":50");
    assert_exact(&text, "\"offset\":-10");
    assert!(text.contains("\"centered\":false"), "{text}");

    let fraccion = valor(parse_settings(
        br#"{"outputs":{"p":{"blending":{"rotate":90.5}}}}"#,
    ));
    let rotate = fraccion.outputs.typed().unwrap()["p"]
        .as_valid()
        .unwrap()
        .blending
        .typed()
        .unwrap()
        .rotate
        .as_ref()
        .unwrap();
    assert_eq!(rotate.as_f64().unwrap().to_bits(), 90.5_f64.to_bits());
    let texto = String::from_utf8(write_settings(&fraccion).unwrap()).unwrap();
    assert!(texto.contains("\"rotate\":90.5"), "{texto}");
}

/// M18: `"opacity":"50"` entra como `JsonValue` y no avisa `TypeMismatch`.
/// El entero sigue sin `.0` (`blending_entero_no_gana_punto_cero`).
#[test]
fn blending_string_no_avisa_el_tipo() {
    let parsed = parse_settings(br#"{"outputs":{"p":{"blending":{"opacity":"50"}}}}"#).unwrap();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let opacity = parsed.value.outputs.typed().unwrap()["p"]
        .as_valid()
        .unwrap()
        .blending
        .typed()
        .unwrap()
        .opacity
        .as_ref()
        .unwrap();
    assert_eq!(opacity.as_str(), Some("50"));
    let text = String::from_utf8(write_settings(&parsed.value).unwrap()).unwrap();
    assert!(text.contains("\"opacity\":\"50\""), "{text}");
}

/// M19: una tupla `[id, show]` abre y se reescribe igual, y avisa que no
/// es una biblia. No es un `ParseError`.
#[test]
fn show_renombrado_a_fsb_avisa() {
    let bytes = br#"["id",{"name":"Welcome","slides":{},"layouts":{}}]"#;
    let parsed = parse_bible(bytes).unwrap();
    assert!(
        parsed.diagnostics.iter().any(|note| {
            note.path.is_empty()
                && note.kind == DiagnosticKind::TypeMismatch
                && note.message.contains("show")
                && note.message.contains("books")
        }),
        "{:?}",
        parsed.diagnostics
    );
    let bible = parsed.value.bible().as_valid().unwrap();
    assert!(bible.books.is_absent());
    assert!(bible.extra.contains_key("slides"));
    assert!(bible.extra.contains_key("layouts"));
    assert_eq!(bible.name.typed().map(String::as_str), Some("Welcome"));
    let text = String::from_utf8(write_bible(&parsed.value).unwrap()).unwrap();
    assert!(semantic_eq(&json_of(text.as_bytes()), &json_of(bytes)));
    assert!(text.contains("\"slides\""), "{text}");
    assert!(!text.contains("\"books\""), "{text}");

    let suelta = parse_bible(br#"{"name":"Suelta"}"#).unwrap();
    assert!(
        suelta.diagnostics.iter().any(|note| {
            note.kind == DiagnosticKind::TypeMismatch && note.message.contains("falta books")
        }),
        "{:?}",
        suelta.diagnostics
    );
    assert!(suelta.value.bible().as_valid().unwrap().books.is_absent());
}

/// Un `.show` objeto suelto no es la tupla `[id, show]`. `parse_show` lo
/// rechaza. El `.fsb` objeto suelto sí se acepta: `fsb_objeto_suelto_se_lee`.
#[test]
fn show_objeto_suelto_se_rechaza() {
    let bytes = br#"{"name":"Welcome","slides":{}}"#;
    let error = parse_show(bytes).unwrap_err();
    assert!(matches!(error, ParseError::NotTuple { .. }), "{error:?}");
}

/// `JSON.parse` se queda con la última `name`. El objeto suelto se guarda
/// con esa sola clave.
#[test]
fn clave_duplicada_en_la_raiz_se_queda_con_la_ultima() {
    let parsed = parse_bible(br#"{"name":"primera","name":"segunda","books":[]}"#).unwrap();
    assert_eq!(
        parsed
            .value
            .bible()
            .as_valid()
            .unwrap()
            .name
            .typed()
            .map(String::as_str),
        Some("segunda")
    );
    assert!(
        parsed.diagnostics.iter().any(|note| {
            note.path.is_empty()
                && note.kind == DiagnosticKind::DuplicateKey
                && note.message.contains("`name`")
        }),
        "{:?}",
        parsed.diagnostics
    );
    let text = String::from_utf8(write_bible(&parsed.value).unwrap()).unwrap();
    assert!(semantic_eq(
        &json_of(text.as_bytes()),
        &json_of(br#"{"name":"segunda","books":[]}"#)
    ));
    assert!(!text.contains("primera"), "{text}");
}

/// El caso del review: `{"name":"A","name":"B"}` dentro de `books` no puede
/// dejar el libro en `Raw`. FreeShow lo abre con el nombre `B`.
#[test]
fn libro_con_clave_duplicada_sigue_tipado() {
    let parsed = parse_bible(
        br#"{"name":"Prueba","books":[{"number":1,"name":"Uno","chapters":[]},{"number":2,"name":"A","name":"B","chapters":[{"number":1}]}]}"#,
    )
    .unwrap();
    let books = parsed
        .value
        .bible()
        .as_valid()
        .unwrap()
        .books
        .typed()
        .unwrap();
    assert_eq!(
        books[0]
            .as_valid()
            .unwrap()
            .name
            .typed()
            .map(String::as_str),
        Some("Uno")
    );
    let recovered = books[1].as_valid().expect("el libro repetido quedó en Raw");
    assert_eq!(recovered.name.typed().map(String::as_str), Some("B"));
    assert_eq!(recovered.number.typed(), Some(&2));
    assert_eq!(
        recovered.chapters.typed().unwrap()[0]
            .as_valid()
            .unwrap()
            .number
            .typed(),
        Some(&1)
    );
    assert!(
        parsed.diagnostics.iter().any(|note| {
            note.path == "books[1]"
                && note.kind == DiagnosticKind::DuplicateKey
                && note.message.contains("`name`")
        }),
        "{:?}",
        parsed.diagnostics
    );
    let text = String::from_utf8(write_bible(&parsed.value).unwrap()).unwrap();
    assert!(semantic_eq(
        &json_of(text.as_bytes()),
        &json_of(
            br#"{"name":"Prueba","books":[{"number":1,"name":"Uno","chapters":[]},{"number":2,"name":"B","chapters":[{"number":1}]}]}"#
        )
    ));
    assert!(text.contains("\"name\":\"B\""), "{text}");
    assert!(!text.contains("\"name\":\"A\""), "{text}");
    let otra = valor(parse_bible(text.as_bytes()));
    assert_eq!(
        otra.bible().as_valid().unwrap().books.typed().unwrap()[1]
            .as_valid()
            .unwrap()
            .name
            .typed()
            .map(String::as_str),
        Some("B")
    );
}
