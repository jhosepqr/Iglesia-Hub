use base64::{Engine as _, engine::general_purpose::STANDARD};
use camino::{Utf8Path, Utf8PathBuf};
use ih_core::{Command, StorageCommand, StorageError, StorageHandle, StorageReply};
use ih_model::{Lenient, Presence};
use ih_store::{
    BackupKind, SaveError, SaveOutcome, ShowId, ZonedDateTime, create_backup_at, open_root,
};
use serde_json::Value;
use std::{collections::BTreeMap, fs, io::Read};
use tokio::sync::oneshot;

const INITIAL: &str = "CANCIÓN ALELUYA";
const RENAMED: &str = "Culto renombrado";
const CLOCK: u64 = 1_796_347_380_000;

fn data() -> (tempfile::TempDir, Utf8PathBuf, ShowId) {
    let directory = tempfile::tempdir().unwrap();
    let root = Utf8PathBuf::from_path_buf(directory.path().to_owned()).unwrap();
    let fixture =
        Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../../qa-fixtures/freeshow-real/FreeShow");
    fs::create_dir(root.join("Shows")).unwrap();
    fs::create_dir(root.join("Config")).unwrap();
    fs::create_dir(root.join("Bibles")).unwrap();
    for file in [format!("{INITIAL}.show"), "X.SHOW".into()] {
        fs::copy(
            fixture.join("Shows").join(&file),
            root.join("Shows").join(&file),
        )
        .unwrap();
    }
    for file in fs::read_dir(fixture.join("Config")).unwrap() {
        let file = file.unwrap();
        fs::copy(
            file.path(),
            root.join("Config").as_std_path().join(file.file_name()),
        )
        .unwrap();
    }
    fs::write(root.join("settings.json"), br#"{"initialized":true}"#).unwrap();
    fs::write(root.join("Bibles/omit.fsb"), b"not part of local backups").unwrap();
    let id = ShowId::new("9b64796815f").unwrap();
    (directory, root, id)
}

async fn request(
    handle: &StorageHandle,
    command: StorageCommand,
) -> Result<StorageReply, StorageError> {
    handle.enqueue(command).await?.wait().await
}

fn bytes(root: &Utf8Path, name: &str) -> Vec<u8> {
    fs::read(root.join("Shows").join(format!("{name}.show"))).unwrap()
}

fn reference() -> Value {
    serde_json::from_str(include_str!("fixtures/freeshow-storage.json")).unwrap()
}

#[test]
fn guarda_en_orden_y_renombra_con_los_bytes_de_freeshow() {
    let (_directory, root, id) = data();
    let source = root.join("Shows").join(format!("{INITIAL}.show"));
    let abandoned = root.join("Shows/.ih-save.tmp-abandonado");
    fs::write(&abandoned, "incomplete").unwrap();
    fs::File::options()
        .write(true)
        .open(&abandoned)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
        .unwrap();
    let golden = reference();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let engine = ih_core::spawn(open_root(&root).unwrap());
        let storage = engine.storage().unwrap();
        let StorageReply::Show(file) = request(storage, StorageCommand::OpenShow(id.clone())).await.unwrap() else { panic!("falta el show") };
        assert!(!abandoned.exists());
        assert!(matches!(request(storage, StorageCommand::SaveShow(id.clone())).await.unwrap(), StorageReply::Saved(SaveOutcome::Unchanged)));
        assert_eq!(bytes(&root, INITIAL), golden["untouched"].as_str().unwrap().as_bytes());

        let mut show = file.show;
        show.private = Presence::Value(Lenient::Valid(true));
        let first = storage.enqueue(StorageCommand::EditShow {
            id: id.clone(), revision: 1, show: Box::new(show.clone()), modified_at: CLOCK,
        }).await.unwrap();
        let first_save = storage.enqueue(StorageCommand::SaveShow(id.clone())).await.unwrap();
        assert!(matches!(first.wait().await.unwrap(), StorageReply::Edited));
        assert!(matches!(first_save.wait().await.unwrap(), StorageReply::Saved(SaveOutcome::Written)));
        assert_eq!(bytes(&root, INITIAL), golden["first"].as_str().unwrap().as_bytes());

        // El worker recibe toda la ráfaga sin esperar confirmaciones entre órdenes.
        show.private = Presence::Value(Lenient::Valid(false));
        let last_edit = storage.enqueue(StorageCommand::EditShow {
            id: id.clone(), revision: 2, show: Box::new(show.clone()), modified_at: CLOCK + 1000,
        }).await.unwrap();
        let last_save = storage.enqueue(StorageCommand::SaveShow(id.clone())).await.unwrap();
        let repeated_save = storage.enqueue(StorageCommand::SaveShow(id.clone())).await.unwrap();
        assert!(matches!(last_edit.wait().await.unwrap(), StorageReply::Edited));
        assert!(matches!(last_save.wait().await.unwrap(), StorageReply::Saved(SaveOutcome::Written)));
        assert!(matches!(repeated_save.wait().await.unwrap(), StorageReply::Saved(SaveOutcome::Unchanged)));
        assert_eq!(bytes(&root, INITIAL), golden["last"].as_str().unwrap().as_bytes());

        assert!(matches!(request(storage, StorageCommand::EditShow {
            id: id.clone(), revision: 1, show: Box::new(show), modified_at: CLOCK,
        }).await, Err(StorageError::Superseded)));

        let occupied = root.join("Shows").join(format!("{RENAMED}.show"));
        fs::write(&occupied, b"unrelated").unwrap();
        assert!(matches!(request(storage, StorageCommand::RenameShow {
            id: id.clone(), revision: 3, name: RENAMED.into(), modified_at: CLOCK + 2000,
        }).await, Err(StorageError::Save(error)) if matches!(*error, SaveError::DestinationExists(_))));
        assert_eq!(fs::read(&occupied).unwrap(), b"unrelated");
        assert_eq!(bytes(&root, INITIAL), golden["last"].as_str().unwrap().as_bytes());
        fs::remove_file(occupied).unwrap();

        let rename = storage.enqueue(StorageCommand::RenameShow {
            id: id.clone(), revision: 3, name: RENAMED.into(), modified_at: CLOCK + 2000,
        }).await.unwrap();
        let after = storage.enqueue(StorageCommand::SaveShow(id.clone())).await.unwrap();
        assert!(matches!(rename.wait().await.unwrap(), StorageReply::Renamed(_)));
        assert!(matches!(after.wait().await.unwrap(), StorageReply::Saved(SaveOutcome::Unchanged)));
        assert!(!source.exists());
        assert_eq!(bytes(&root, RENAMED), golden["renamed"].as_str().unwrap().as_bytes());

        let (reply, response) = oneshot::channel();
        engine.try_send(Command::OpenShow { id: ih_core::ShowId::new(id.as_str()).unwrap(), generation: 1, reply }).unwrap();
        assert!(response.await.unwrap().is_ok());

        let StorageReply::Backup(report) = request(storage, StorageCommand::Backup {
            kind: BackupKind::Manual, user_data: None,
        }).await.unwrap() else { panic!("falta el ZIP") };
        assert!(report.skipped.is_empty());
        assert_eq!(report.path.parent(), Some(root.join("Backups").as_path()));
        compare_entries(&report.path, &golden);
    });
}

fn compare_entries(path: &Utf8Path, golden: &Value) {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut entries = BTreeMap::new();
    for index in 0..zip.len() {
        let mut file = zip.by_index(index).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        assert!(
            entries
                .insert(file.name().unwrap().into_owned(), bytes)
                .is_none()
        );
    }
    let expected: BTreeMap<_, _> = golden["entries"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, content)| {
            (
                name.clone(),
                STANDARD.decode(content.as_str().unwrap()).unwrap(),
            )
        })
        .collect();
    assert_eq!(
        entries.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>()
    );
    for (name, expected) in expected {
        assert_eq!(entries[&name], expected, "{name}");
    }
}

#[test]
fn los_zip_manual_y_automatico_conservan_nombre_y_entradas() {
    let (_directory, root, _) = data();
    let golden = reference();
    fs::remove_file(root.join("Shows").join(format!("{INITIAL}.show"))).unwrap();
    fs::write(
        root.join("Shows").join(format!("{RENAMED}.show")),
        golden["renamed"].as_str().unwrap(),
    )
    .unwrap();
    let time: ZonedDateTime = "2026-12-03T22:23:02-03:00[-03:00]".parse().unwrap();
    for (kind, key) in [
        (BackupKind::Manual, "manual"),
        (BackupKind::Automatic, "automatic"),
    ] {
        let report = create_backup_at(&root, None, kind, &time).unwrap();
        let expected = Utf8Path::new(golden[key].as_str().unwrap());
        assert!(report.skipped.is_empty());
        assert_eq!(report.path, root.join(expected));
        compare_entries(&report.path, &golden);
    }
}

#[test]
fn renombrar_solo_las_mayusculas_conserva_una_entrada() {
    let (_directory, root, id) = data();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let name = INITIAL.to_lowercase();
    runtime.block_on(async {
        let engine = ih_core::spawn(open_root(&root).unwrap());
        assert!(matches!(
            request(
                engine.storage().unwrap(),
                StorageCommand::RenameShow {
                    id,
                    revision: 1,
                    name: name.clone(),
                    modified_at: CLOCK
                },
            )
            .await
            .unwrap(),
            StorageReply::Renamed(_)
        ));
    });
    let names: Vec<_> = fs::read_dir(root.join("Shows"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), 2);
    assert!(names.contains(&format!("{name}.show")));
    assert!(names.contains(&"X.SHOW".to_owned()));
}

#[test]
fn recargar_tras_un_conflicto_permite_guardar_sin_perder_la_edicion_externa() {
    let (_directory, root, id) = data();
    let path = root.join("Shows").join(format!("{INITIAL}.show"));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let engine = ih_core::spawn(open_root(&root).unwrap());
        let storage = engine.storage().unwrap();
        let StorageReply::Show(file) = request(storage, StorageCommand::OpenShow(id.clone()))
            .await
            .unwrap()
        else {
            panic!("falta el show");
        };
        let mut show = file.show;
        show.private = Presence::Value(Lenient::Valid(true));
        request(
            storage,
            StorageCommand::EditShow {
                id: id.clone(),
                revision: 1,
                show: Box::new(show),
                modified_at: CLOCK,
            },
        )
        .await
        .unwrap();

        let mut external: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        external[1]["extra_externo"] = Value::Bool(true);
        fs::write(&path, serde_json::to_vec(&external).unwrap()).unwrap();
        assert!(
            matches!(request(storage, StorageCommand::SaveShow(id.clone())).await,
            Err(StorageError::Save(error)) if matches!(*error, SaveError::Conflict(_)))
        );

        let StorageReply::Show(file) = request(storage, StorageCommand::ReloadShow(id.clone()))
            .await
            .unwrap()
        else {
            panic!("falta el show recargado");
        };
        let mut show = file.show;
        show.private = Presence::Value(Lenient::Valid(true));
        request(
            storage,
            StorageCommand::EditShow {
                id: id.clone(),
                revision: 2,
                show: Box::new(show),
                modified_at: CLOCK + 1000,
            },
        )
        .await
        .unwrap();
        assert!(matches!(
            request(storage, StorageCommand::SaveShow(id))
                .await
                .unwrap(),
            StorageReply::Saved(SaveOutcome::Written)
        ));
    });
    let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(saved[1]["extra_externo"], true);
    assert_eq!(saved[1]["private"], true);
}
