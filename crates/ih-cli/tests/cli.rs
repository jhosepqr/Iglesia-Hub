use std::{fs, process::Command};
use tempfile::TempDir;

fn fixture(show: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("Shows")).unwrap();
    fs::create_dir(dir.path().join("Config")).unwrap();
    fs::write(
        dir.path().join("Config/projects.json"),
        r#"{"projects":{"culto":{"shows":[{"id":"a"}]}}}"#,
    )
    .unwrap();
    fs::write(dir.path().join("Shows/a.show"), show).unwrap();
    dir
}

#[test]
fn imprime_id_y_texto_al_avanzar_dos_diapositivas() {
    let dir = fixture(
        r#"["a",{"slides":{"uno":{"items":[{"lines":[{"text":[{"value":"Inicio"}]}]}]},"dos":{"items":[{"lines":[{"text":[{"value":"Segunda"}]}]}]},"tres":{"items":[{"lines":[{"text":[{"value":"Tercera"}]}]}]}}}]"#,
    );
    let output = Command::new(env!("CARGO_BIN_EXE_ih-cli"))
        .arg(dir.path())
        .args(["open", "culto", "next", "next", "snapshot"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "culto\ta\tuno\nInicio\nculto\ta\tdos\nSegunda\nculto\ta\ttres\nTercera\nculto\ta\ttres\nTercera\n"
    );
}

#[test]
fn un_show_truncado_devuelve_error() {
    let dir = fixture(r#"["a",{"name":"incompleta","slides":"#);
    let output = Command::new(env!("CARGO_BIN_EXE_ih-cli"))
        .arg(dir.path())
        .args(["open", "culto"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("presentación a"));
}

#[test]
fn edita_deshace_rehace_y_guarda_solo_al_pedirlo() {
    let original = r#"["a",{"name":"Inicio","extraAjeno":{"n":9007199254740993}},"cola"]"#;
    let dir = fixture(original);
    let path = dir.path().join("Shows/a.show");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ih-cli"))
            .arg(dir.path())
            .args(args)
            .output()
            .unwrap()
    };
    let preview = run(&["edit", "a", "rename", "Nuevo", "undo"]);
    assert!(preview.status.success());
    assert_eq!(String::from_utf8(preview.stdout).unwrap().trim(), "Inicio");
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let saved = run(&[
        "edit", "a", "rename", "Nuevo", "undo", "redo", "save", "rename", "Final", "save",
    ]);
    assert!(
        saved.status.success(),
        "{}",
        String::from_utf8_lossy(&saved.stderr)
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original.replace("Inicio", "Final")
    );
}

#[test]
fn consulta_biblia_por_referencia_y_texto() {
    let dir = fixture(r#"["a",{}]"#);
    fs::create_dir(dir.path().join("Bibles")).unwrap();
    fs::write(dir.path().join("Bibles/prueba.fsb"), r#"["r",{"name":"Prueba","books":[{"name":"Génesis","abbreviation":"Gn","chapters":[{"number":1,"verses":[{"number":3,"value":"Sea la luz"}]}]}]}]"#).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ih-cli"))
            .arg(dir.path())
            .args(args)
            .output()
            .unwrap()
    };
    let verse = run(&["bible", "r", "verse", "GENESIS", "1", "3"]);
    assert!(
        verse.status.success(),
        "{}",
        String::from_utf8_lossy(&verse.stderr)
    );
    assert_eq!(
        String::from_utf8(verse.stdout).unwrap().trim(),
        "Sea la luz"
    );
    let hits = run(&["bible", "r", "search", "LUZ"]);
    assert!(hits.status.success());
    assert_eq!(
        String::from_utf8(hits.stdout).unwrap().trim(),
        "Génesis 1:3\tSea la luz"
    );
    assert!(
        !run(&["bible", "r", "verse", "Inexistente", "1", "3"])
            .status
            .success()
    );
}

#[test]
fn importa_txt_utf8_y_el_motor_puede_abrirlo() {
    let dir = fixture(r#"["a",{}]"#);
    let source = dir.path().join("letra.txt");
    let destination = dir.path().join("Shows/nuevo.show");
    fs::write(
        &source,
        "\u{feff}[Verso]\r\nPrimera línea\r\n\r\n[Coro]\r\nSegunda línea\r\n",
    )
    .unwrap();
    let import = || {
        Command::new(env!("CARGO_BIN_EXE_ih-cli"))
            .arg(dir.path())
            .args(["import-txt", "nuevo", "Canción"])
            .arg(&source)
            .arg(&destination)
            .output()
            .unwrap()
    };
    let result = import();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let original = fs::read_to_string(&destination).unwrap();
    assert!(!import().status.success());
    assert_eq!(fs::read_to_string(&destination).unwrap(), original);
    fs::write(
        dir.path().join("Config/projects.json"),
        r#"{"projects":{"culto":{"shows":[{"id":"nuevo"}]}}}"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ih-cli"))
        .arg(dir.path())
        .args(["open", "culto", "next"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "culto\tnuevo\tslide-1\nPrimera línea\nculto\tnuevo\tslide-2\nSegunda línea\n"
    );
}

#[test]
fn editar_un_fragmento_conserva_estilo_y_respeta_el_historial() {
    let dir = fixture(
        r#"["a",{"slides":{"s":{"items":[{"lines":[{"text":[{"value":"Antes","style":"color: red"},{"value":" intacto"}]}]}]}}}]"#,
    );
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ih-cli"))
            .arg(dir.path())
            .args(args)
            .output()
            .unwrap()
    };
    assert!(
        !run(&["edit", "a", "text", "s", "0", "1", "0", "Error", "save"])
            .status
            .success()
    );
    let outcome = run(&[
        "edit", "a", "text", "s", "0", "0", "0", "Después", "rename", "Título", "undo", "undo",
        "redo", "save",
    ]);
    assert!(
        outcome.status.success(),
        "{}",
        String::from_utf8_lossy(&outcome.stderr)
    );
    let written = fs::read_to_string(dir.path().join("Shows/a.show")).unwrap();
    assert!(written.contains(r#"{"value":"Después","style":"color: red"},{"value":" intacto"}"#));
    assert!(!written.contains("Título"));
    let output = run(&["open", "culto"]);
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("Después intacto")
    );
}

#[test]
fn protege_los_offsets_al_editar_una_linea_con_acordes() {
    let original = r#"["a",{"slides":{"s":{"items":[{"lines":[{"text":[{"value":"Dios"}],"chords":[{"key":"C","pos":3}]}]}]}}}]"#;
    let dir = fixture(original);
    let result = Command::new(env!("CARGO_BIN_EXE_ih-cli"))
        .arg(dir.path())
        .args(["edit", "a", "text", "s", "0", "0", "0", "Fe", "save"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("acordes"));
    assert_eq!(
        fs::read_to_string(dir.path().join("Shows/a.show")).unwrap(),
        original
    );
}
