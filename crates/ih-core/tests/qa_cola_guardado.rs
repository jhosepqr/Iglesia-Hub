//! Tests de QA para el PR #22 (cola de guardado, renombrado, timestamps, limpieza).
use camino::{Utf8Path, Utf8PathBuf};
use ih_core::{StorageCommand, StorageError, StorageHandle, StorageReply};
use ih_model::{Lenient, Presence};
use ih_store::{SaveOutcome, ShowId, open_root};
use std::{collections::BTreeSet, fs};

const INITIAL: &str = "CANCIÓN ALELUYA";

fn data() -> (tempfile::TempDir, Utf8PathBuf, ShowId) {
    let directory = tempfile::tempdir().unwrap();
    let root = Utf8PathBuf::from_path_buf(directory.path().to_owned()).unwrap();
    let fixture =
        Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../../qa-fixtures/freeshow-real/FreeShow");
    fs::create_dir(root.join("Shows")).unwrap();
    fs::create_dir(root.join("Config")).unwrap();
    fs::copy(
        fixture.join(format!("Shows/{INITIAL}.show")),
        root.join(format!("Shows/{INITIAL}.show")),
    )
    .unwrap();
    for file in fs::read_dir(fixture.join("Config")).unwrap() {
        let file = file.unwrap();
        fs::copy(
            file.path(),
            root.join("Config").as_std_path().join(file.file_name()),
        )
        .unwrap();
    }
    (directory, root, ShowId::new("9b64796815f").unwrap())
}

async fn request(h: &StorageHandle, c: StorageCommand) -> Result<StorageReply, StorageError> {
    h.enqueue(c).await?.wait().await
}

fn listing(dir: &Utf8Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect()
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
}

/// Abrir el motor y solo leer no cambia nada en la carpeta de datos.
#[test]
fn qa_abrir_sin_editar_no_toca_la_carpeta() {
    let (_d, root, id) = data();
    let antes_shows = listing(&root.join("Shows"));
    let antes_config = listing(&root.join("Config"));
    let antes = fs::read(root.join(format!("Shows/{INITIAL}.show"))).unwrap();
    rt().block_on(async {
        let engine = ih_core::spawn(open_root(&root).unwrap());
        let s = engine.storage().unwrap();
        request(s, StorageCommand::OpenShow(id.clone()))
            .await
            .unwrap();
        let r = request(s, StorageCommand::SaveShow(id)).await.unwrap();
        assert!(matches!(r, StorageReply::Saved(SaveOutcome::Unchanged)));
    });
    assert_eq!(listing(&root.join("Shows")), antes_shows);
    assert_eq!(listing(&root.join("Config")), antes_config);
    assert_eq!(
        fs::read(root.join(format!("Shows/{INITIAL}.show"))).unwrap(),
        antes
    );
}

/// Renombrar cambiando solo mayúsculas deja un único archivo con la grafía nueva.
#[test]
fn qa_renombrar_solo_mayusculas() {
    let (_d, root, id) = data();
    let nuevo = INITIAL.to_lowercase();
    rt().block_on(async {
        let engine = ih_core::spawn(open_root(&root).unwrap());
        let s = engine.storage().unwrap();
        request(s, StorageCommand::OpenShow(id.clone()))
            .await
            .unwrap();
        let r = request(
            s,
            StorageCommand::RenameShow {
                id: id.clone(),
                revision: 1,
                name: nuevo.clone(),
                modified_at: 1_796_347_380_000,
            },
        )
        .await
        .unwrap();
        assert!(matches!(r, StorageReply::Renamed(_)));
    });
    let shows = listing(&root.join("Shows"));
    assert_eq!(
        shows,
        BTreeSet::from([format!("{nuevo}.show")]),
        "{shows:?}"
    );
    let v: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(format!("Shows/{nuevo}.show"))).unwrap())
            .unwrap();
    assert_eq!(v[1]["name"], nuevo);
}

/// Después de renombrar, editar y guardar escribe en el archivo nuevo y no
/// resucita el viejo.
#[test]
fn qa_editar_despues_de_renombrar_escribe_en_el_archivo_nuevo() {
    let (_d, root, id) = data();
    rt().block_on(async {
        let engine = ih_core::spawn(open_root(&root).unwrap());
        let s = engine.storage().unwrap();
        let StorageReply::Show(file) = request(s, StorageCommand::OpenShow(id.clone()))
            .await
            .unwrap()
        else {
            panic!()
        };
        request(
            s,
            StorageCommand::RenameShow {
                id: id.clone(),
                revision: 1,
                name: "Nuevo".into(),
                modified_at: 1,
            },
        )
        .await
        .unwrap();
        let mut show = file.show;
        show.name = Presence::Value(Lenient::Valid("Nuevo".into()));
        show.private = Presence::Value(Lenient::Valid(true));
        request(
            s,
            StorageCommand::EditShow {
                id: id.clone(),
                revision: 2,
                show: Box::new(show),
                modified_at: 2,
            },
        )
        .await
        .unwrap();
        let r = request(s, StorageCommand::SaveShow(id)).await.unwrap();
        assert!(matches!(r, StorageReply::Saved(SaveOutcome::Written)));
    });
    assert_eq!(
        listing(&root.join("Shows")),
        BTreeSet::from(["Nuevo.show".to_string()])
    );
    let v: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("Shows/Nuevo.show")).unwrap()).unwrap();
    assert_eq!(v[1]["private"], true);
    assert_eq!(v[1]["timestamps"]["modified"], 2);
}

/// FreeShow hace `set("timestamps.modified", now)`: conserva el resto de
/// `timestamps` aunque `created` no sea un número.
#[test]
fn qa_editar_conserva_timestamps_no_tipados() {
    let (_d, root, id) = data();
    let path = root.join(format!("Shows/{INITIAL}.show"));
    let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    v[1]["timestamps"] = serde_json::json!({"created": "ayer", "used": 5, "otro": "x"});
    fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
    rt().block_on(async {
        let engine = ih_core::spawn(open_root(&root).unwrap());
        let s = engine.storage().unwrap();
        let StorageReply::Show(file) = request(s, StorageCommand::OpenShow(id.clone()))
            .await
            .unwrap()
        else {
            panic!()
        };
        let mut show = file.show;
        show.private = Presence::Value(Lenient::Valid(true));
        request(
            s,
            StorageCommand::EditShow {
                id: id.clone(),
                revision: 1,
                show: Box::new(show),
                modified_at: 7,
            },
        )
        .await
        .unwrap();
        request(s, StorageCommand::SaveShow(id)).await.unwrap();
    });
    let v: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        v[1]["timestamps"]["created"], "ayer",
        "{}",
        v[1]["timestamps"]
    );
    assert_eq!(v[1]["timestamps"]["used"], 5);
    assert_eq!(v[1]["timestamps"]["otro"], "x");
    assert_eq!(v[1]["timestamps"]["modified"], 7);
}

/// La limpieza al arrancar no borra un archivo del usuario reciente ni uno ajeno.
#[test]
fn qa_limpieza_no_borra_archivos_del_usuario() {
    let (_d, root, id) = data();
    fs::write(root.join("Shows/Mi canción.show.tmp-copia"), b"reciente").unwrap();
    fs::write(root.join("Shows/notas.txt"), b"x").unwrap();
    rt().block_on(async {
        let engine = ih_core::spawn(open_root(&root).unwrap());
        request(engine.storage().unwrap(), StorageCommand::OpenShow(id))
            .await
            .unwrap();
    });
    assert!(root.join("Shows/Mi canción.show.tmp-copia").exists());
    assert!(root.join("Shows/notas.txt").exists());
}
