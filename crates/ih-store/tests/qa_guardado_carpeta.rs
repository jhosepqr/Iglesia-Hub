//! QA del guardado (#20): guardar no cambia el listado de FreeShow ni deja
//! archivos nuevos en la carpeta de datos, y los stores salen con el formato
//! de Conf (`store.ts:121`: `JSON.stringify(v, null, "\t")`, sin salto final).

use camino::Utf8PathBuf;
use ih_model::{JsonValue, Lenient, Presence};
use ih_store::{SaveOutcome, ShowId, open_root};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn fixture() -> &'static Path {
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../qa-fixtures/freeshow-real/FreeShow"
    ))
}

fn copy(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let target = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn files(root: &Path) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path.clone());
            }
            out.insert(path.strip_prefix(root).unwrap().to_path_buf());
        }
    }
    out
}

fn data_copy() -> (tempfile::TempDir, Utf8PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    copy(fixture(), dir.path());
    // FreeShow reabre X.SHOW como X.show en Windows. Es una copia de
    // Welcome.show y tiene el mismo ID. La prueba de duplicados es aparte.
    fs::remove_file(dir.path().join("Shows/X.SHOW")).unwrap();
    let root = Utf8PathBuf::from_path_buf(dir.path().to_owned()).unwrap();
    (dir, root)
}

#[test]
fn qa_guardar_no_cambia_el_listado_de_shows() {
    let (_dir, root) = data_copy();
    let data = open_root(&root).unwrap();
    let before: Vec<_> = data.list_shows().iter().map(|r| r.path.clone()).collect();
    let mut show = data.edit_show(&ShowId::new("default").unwrap()).unwrap();
    show.value.show.private = Presence::Value(Lenient::Valid(true));
    assert_eq!(show.save().unwrap(), SaveOutcome::Written);
    let after: Vec<_> = open_root(&root)
        .unwrap()
        .list_shows()
        .iter()
        .map(|r| r.path.clone())
        .collect();
    assert_eq!(before, after);
}

#[test]
fn qa_guardar_no_deja_archivos_nuevos_en_la_carpeta_de_datos() {
    let (dir, root) = data_copy();
    let before = files(dir.path());
    let data = open_root(&root).unwrap();

    let mut show = data.edit_show(&ShowId::new("default").unwrap()).unwrap();
    show.value.show.private = Presence::Value(Lenient::Valid(true));
    assert_eq!(show.save().unwrap(), SaveOutcome::Written);

    let mut synced = data.edit_synced_settings().unwrap();
    synced.value.custom_metadata =
        Presence::Value(JsonValue::from(serde_json::json!({"qa": "carpeta"})));
    assert_eq!(synced.save().unwrap(), SaveOutcome::Written);

    let after = files(dir.path());
    let nuevos: Vec<_> = after.difference(&before).collect();
    let borrados: Vec<_> = before.difference(&after).collect();
    assert!(
        nuevos.is_empty(),
        "archivos nuevos en la carpeta de datos: {nuevos:?}"
    );
    assert!(borrados.is_empty(), "archivos borrados: {borrados:?}");
}

#[test]
fn qa_settings_synced_sale_con_tabs_como_freeshow() {
    let (_dir, root) = data_copy();
    let data = open_root(&root).unwrap();
    let mut synced = data.edit_synced_settings().unwrap();
    synced.value.custom_metadata =
        Presence::Value(JsonValue::from(serde_json::json!({"qa": "formato"})));
    assert_eq!(synced.save().unwrap(), SaveOutcome::Written);
    let bytes = fs::read(root.join("Config/settings_synced.json")).unwrap();
    assert!(
        bytes.starts_with(b"{\n\t\""),
        "Conf escribe con tabs (store.ts:121)"
    );
    assert_ne!(bytes.last(), Some(&b'\n'), "Conf no agrega salto final");
}
