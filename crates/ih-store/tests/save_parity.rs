use camino::{Utf8Path, Utf8PathBuf};
use ih_model::{JsonValue, Lenient, Presence};
use ih_store::{SaveError, SaveOutcome, ShowId, open_root};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::sync::Barrier;

const SHOW: &str = "Shows/CANCIÓN ALELUYA.show";
const PROJECTS: &str = "Config/projects.json";
const SYNCED: &str = "Config/settings_synced.json";
const SETTINGS: &str = "settings.json";

fn fixture() -> &'static Path {
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../qa-fixtures/freeshow-real/FreeShow"
    ))
}

fn read_json(path: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn el_guardado_coincide_con_freeshow_y_preserva_los_campos_futuros() {
    let dir = tempfile::tempdir().unwrap();
    let root = Utf8PathBuf::from_path_buf(dir.path().to_owned()).unwrap();
    fs::create_dir(root.join("Shows")).unwrap();
    fs::create_dir(root.join("Config")).unwrap();

    let mut show_json = read_json(fixture().join(SHOW));
    let mut projects_json = read_json(fixture().join(PROJECTS));
    let mut synced_json = read_json(fixture().join(SYNCED));
    for json in [&mut show_json[1], &mut projects_json, &mut synced_json] {
        json["parityFuture"] = json!({"labels": ["Iglesia", null, "ñ"]});
    }

    // Sangría y final de línea deliberadamente distintos al serializador Rust.
    let initial: Vec<_> = [
        (SHOW, show_json),
        (PROJECTS, projects_json),
        (SYNCED, synced_json),
    ]
    .into_iter()
    .map(|(name, json)| (name, serde_json::to_vec_pretty(&json).unwrap()))
    .chain([(
        SETTINGS,
        include_bytes!("fixtures/settings-input.json").to_vec(),
    )])
    .collect();
    for (name, bytes) in &initial {
        fs::write(root.join(name), bytes).unwrap();
    }

    let data = open_root(&root).unwrap();
    let mut show = data
        .edit_show(&ShowId::new("9b64796815f").unwrap())
        .unwrap();
    let mut projects = data.edit_projects().unwrap();
    let mut synced = data.edit_synced_settings().unwrap();
    let mut settings = data.edit_settings().unwrap();

    for result in [show.save(), projects.save(), synced.save(), settings.save()] {
        assert_eq!(result.unwrap(), SaveOutcome::Unchanged);
    }
    for (name, bytes) in &initial {
        assert_eq!(fs::read(root.join(name)).unwrap(), *bytes, "{name}");
    }
    assert_eq!(fs::read_dir(root.join("Config")).unwrap().count(), 2);

    show.value.show.private = Presence::Value(Lenient::Valid(true));
    let Presence::Value(Lenient::Valid(by_id)) = &mut projects.value.projects else {
        panic!("mapa de proyectos");
    };
    let Lenient::Valid(project) = by_id.get_mut("96815fc992d").unwrap() else {
        panic!("proyecto de prueba");
    };
    project.name = Presence::Value(Lenient::Valid("Culto actualizado".into()));
    synced.value.custom_metadata = Presence::Value(JsonValue::from(
        json!({"parity": {"name": "Datos de prueba"}}),
    ));
    settings.value.out_locked = Presence::Value(Lenient::Valid(true));

    for result in [show.save(), projects.save(), synced.save(), settings.save()] {
        assert_eq!(result.unwrap(), SaveOutcome::Written);
    }
    let golden: Value = serde_json::from_str(include_str!("fixtures/freeshow-save.json")).unwrap();
    for (name, key) in [
        (SHOW, "show"),
        (PROJECTS, "projects"),
        (SYNCED, "synced"),
        (SETTINGS, "settings"),
    ] {
        let expected = golden[key].as_str().unwrap().as_bytes();
        assert_eq!(fs::read(root.join(name)).unwrap(), expected, "{name}");
        if name == SHOW {
            assert!(!expected.contains(&b'\n'), "el .show sale compacto");
        } else {
            assert!(expected.starts_with(b"{\n\t\""));
            assert_ne!(expected.last(), Some(&b'\n'));
        }
    }

    for (directory, count) in [
        (root.as_path(), 3),
        (&root.join("Shows"), 1),
        (&root.join("Config"), 2),
    ] {
        assert_eq!(
            fs::read_dir(directory).unwrap().count(),
            count,
            "{directory}"
        );
    }

    // El propio reemplazo actualiza la base y permite editar otra vez.
    settings.value.out_locked = Presence::Value(Lenient::Valid(false));
    assert_eq!(settings.save().unwrap(), SaveOutcome::Written);
    assert_eq!(settings.save().unwrap(), SaveOutcome::Unchanged);
    assert_eq!(read_json(root.join(SETTINGS))["outLocked"], false);
}

#[test]
fn dos_sesiones_concurrentes_no_se_sobrescriben() {
    let dir = tempfile::tempdir().unwrap();
    let root = Utf8Path::from_path(dir.path()).unwrap();
    fs::write(root.join(SETTINGS), b"{}").unwrap();
    let data = open_root(root).unwrap();
    let mut first = data.edit_settings().unwrap();
    let mut second = data.edit_settings().unwrap();
    first.value.initialized = Presence::Value(Lenient::Valid(true));
    second.value.initialized = Presence::Value(Lenient::Valid(false));
    let start = Barrier::new(2);

    let (a, b) = std::thread::scope(|s| {
        let left = s.spawn(|| {
            start.wait();
            first.save()
        });
        let right = s.spawn(|| {
            start.wait();
            second.save()
        });
        (left.join().unwrap(), right.join().unwrap())
    });

    let winner = match (a, b) {
        (Ok(SaveOutcome::Written), Err(SaveError::Conflict(_))) => true,
        (Err(SaveError::Conflict(_)), Ok(SaveOutcome::Written)) => false,
        otherwise => panic!("una sola sesión debe escribir: {otherwise:?}"),
    };
    assert_eq!(read_json(root.join(SETTINGS))["initialized"], winner);
}
