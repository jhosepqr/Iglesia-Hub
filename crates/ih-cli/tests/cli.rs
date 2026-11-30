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
