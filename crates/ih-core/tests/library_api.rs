use camino::{Utf8Path, Utf8PathBuf};
use ih_core::{
    BibleId, Catalog, Change, Command, EngineError, EngineHandle, OpenedBible, OpenedShow, ShowId,
    Warning, WarningCode, open_root, open_root_with_documents,
};
use std::{
    collections::BTreeSet,
    fs,
    io::ErrorKind,
    sync::Arc,
    time::{Duration, SystemTime},
};
use tokio::sync::oneshot;

const SHOW: &str = "default";
const BIBLE: &str = "ba68940aaa8";
const BIBLE_FILE: &str = "RV1909 muestra.fsb";

fn fixture() -> (tempfile::TempDir, Utf8PathBuf) {
    fn copy_tree(src: &Utf8Path, dest: &Utf8Path) {
        fs::create_dir_all(dest).unwrap();
        for entry in fs::read_dir(src).unwrap() {
            let entry = entry.unwrap();
            let from = Utf8PathBuf::from_path_buf(entry.path()).unwrap();
            let to = dest.join(entry.file_name().to_str().unwrap());
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                copy_tree(&from, &to);
            } else if kind.is_file() {
                fs::copy(from, to).unwrap();
            }
        }
    }

    let temp = tempfile::tempdir().unwrap();
    let root = Utf8PathBuf::from_path_buf(temp.path().join("FreeShow")).unwrap();
    let source =
        Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../../qa-fixtures/freeshow-real/FreeShow");
    copy_tree(&source, &root);
    (temp, root)
}

fn unique_ids(root: &Utf8Path) {
    // En Windows y en APFS no sensible a mayúsculas, ambos aliases son
    // candidatos válidos y colisionan con los IDs que abren los tests.
    fs::remove_file(root.join("Shows/X.SHOW")).unwrap();
    fs::remove_file(root.join("Bibles/B.FSB")).unwrap();
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
}

async fn list(engine: &EngineHandle) -> Catalog {
    let (reply, result) = oneshot::channel();
    engine.try_send(Command::ListLibrary { reply }).unwrap();
    result.await.unwrap().unwrap()
}

fn request_show(
    engine: &EngineHandle,
    id: &str,
    generation: u64,
) -> oneshot::Receiver<Result<Arc<OpenedShow>, EngineError>> {
    let (reply, result) = oneshot::channel();
    engine
        .try_send(Command::OpenShow {
            id: ShowId::new(id).unwrap(),
            generation,
            reply,
        })
        .unwrap();
    result
}

fn request_bible(
    engine: &EngineHandle,
    id: &str,
    generation: u64,
) -> oneshot::Receiver<Result<Arc<OpenedBible>, EngineError>> {
    let (reply, result) = oneshot::channel();
    engine
        .try_send(Command::OpenBible {
            id: BibleId::new(id).unwrap(),
            generation,
            reply,
        })
        .unwrap();
    result
}

fn assert_stale<T>(result: Result<T, EngineError>, expected: &str, generation: u64) {
    assert!(
        matches!(result, Err(EngineError::Stale { id, current_generation })
        if id == expected && current_generation == generation)
    );
}

fn has_warning(warnings: &[Warning], code: WarningCode, file: &str) -> bool {
    warnings.iter().any(|warning| {
        warning.code == code && warning.path.file_name() == Some(file) && !warning.detail.is_empty()
    })
}

#[test]
fn scans_the_whole_fixture_with_warnings_and_keeps_the_root_unchanged() {
    let (_temp, root) = fixture();
    let shows = root.join("Shows");
    let bibles = root.join("Bibles");
    let abandoned = shows.join(".ih-save.tmp-canary");
    fs::write(&abandoned, b"temporal que no debe borrarse").unwrap();
    fs::File::options()
        .write(true)
        .open(&abandoned)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(3600))
        .unwrap();
    fs::write(shows.join("roto.show"), b"esto no es JSON").unwrap();
    fs::write(bibles.join("rota.fsb"), b"[").unwrap();
    fs::write(
        bibles.join("sin-id.fsb"),
        br#"{"name":"Sin ID","books":[]}"#,
    )
    .unwrap();
    fs::write(bibles.join("bom.fsb"), b"\xef\xbb\xbf[\"id-bom\",{}]").unwrap();

    fn names(folder: &Utf8Path, extension: &str) -> BTreeSet<String> {
        fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| {
                name.rsplit_once('.')
                    .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case(extension))
            })
            .collect()
    }

    runtime().block_on(async {
        let engine = open_root(&root).unwrap();
        let mut events = engine.subscribe();
        assert_stale(request_show(&engine, SHOW, 0).await.unwrap(), SHOW, 0);
        assert_stale(request_bible(&engine, BIBLE, 1).await.unwrap(), BIBLE, 0);
        assert!(engine.storage().is_none());

        let catalog = list(&engine).await;
        assert_eq!(catalog.generation, 1);
        assert_eq!(
            events.recv().await.unwrap().change,
            Change::LibraryListed(catalog.clone())
        );
        assert_eq!(
            catalog
                .shows
                .iter()
                .map(|show| show.path.file_name().unwrap().to_owned())
                .collect::<BTreeSet<_>>(),
            names(&shows, "show")
        );
        assert_eq!(
            catalog
                .bibles
                .iter()
                .map(|bible| bible.path.file_name().unwrap().to_owned())
                .collect::<BTreeSet<_>>(),
            names(&bibles, "fsb")
        );

        let show = |name| {
            catalog
                .shows
                .iter()
                .find(|show| show.path.file_name() == Some(name))
                .unwrap()
        };
        let bible = |name| {
            catalog
                .bibles
                .iter()
                .find(|bible| bible.path.file_name() == Some(name))
                .unwrap()
        };
        assert!(has_warning(
            &show("roto.show").warnings,
            WarningCode::Corrupt,
            "roto.show"
        ));
        assert!(has_warning(
            &bible("rota.fsb").warnings,
            WarningCode::Corrupt,
            "rota.fsb"
        ));
        let no_id = bible("sin-id.fsb");
        assert_eq!(no_id.name, "Sin ID");
        assert!(no_id.id.is_none());
        assert!(has_warning(
            &no_id.warnings,
            WarningCode::MissingId,
            "sin-id.fsb"
        ));
        assert!(has_warning(
            &bible("bom.fsb").warnings,
            WarningCode::LeadingBom,
            "bom.fsb"
        ));
        assert!(BibleId::new("").is_none());
        assert!(matches!(request_bible(&engine, "Sin ID", 1).await.unwrap(),
            Err(EngineError::NotFound { id }) if id == "Sin ID"
        ));

        let x = show("X.SHOW");
        if shows.join("X.show").exists() {
            assert_eq!(x.id.as_deref(), Some(SHOW));
            assert!(has_warning(&x.warnings, WarningCode::DuplicateId, "X.SHOW"));
            assert!(has_warning(
                &show("Welcome.show").warnings,
                WarningCode::DuplicateId,
                "Welcome.show"
            ));
        } else {
            assert!(x.id.is_none());
            assert!(has_warning(
                &x.warnings,
                WarningCode::CaseMismatch,
                "X.SHOW"
            ));
        }
        let b = bible("B.FSB");
        if bibles.join("B.fsb").exists() {
            assert_eq!(b.id.as_deref(), Some(BIBLE));
            assert!(has_warning(&b.warnings, WarningCode::DuplicateId, "B.FSB"));
        } else {
            assert!(b.id.is_none());
            assert!(has_warning(&b.warnings, WarningCode::CaseMismatch, "B.FSB"));
        }
        assert_eq!(list(&engine).await.generation, 2);
        assert_eq!(
            fs::read(&abandoned).unwrap(),
            b"temporal que no debe borrarse"
        );
    });
}

#[test]
fn opens_by_id_and_reports_stale_on_generation_identity_or_deletion() {
    let (_temp, root) = fixture();
    unique_ids(&root);
    runtime().block_on(async {
        let engine = open_root(&root).unwrap();
        let first = list(&engine).await;
        let opened = request_show(&engine, SHOW, first.generation)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(opened.id().as_str(), SHOW);
        assert!(opened.slides().len() > 0);
        let bible = request_bible(&engine, BIBLE, first.generation)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(bible.id.as_str(), BIBLE);
        assert_eq!(bible.books[0].chapters[0].verses[0].number, 1.0);
        assert_eq!(
            bible.books[0].chapters[0].verses[0].text,
            "En el principio crió Dios los cielos y la tierra."
        );

        let second = list(&engine).await;
        assert_stale(
            request_show(&engine, SHOW, first.generation).await.unwrap(),
            SHOW,
            second.generation,
        );
        assert_stale(
            request_bible(&engine, BIBLE, first.generation)
                .await
                .unwrap(),
            BIBLE,
            second.generation,
        );

        let show_path = root.join("Shows/Welcome.show");
        let bible_path = root.join("Bibles").join(BIBLE_FILE);
        let mut show_bytes: serde_json::Value =
            serde_json::from_slice(&fs::read(&show_path).unwrap()).unwrap();
        let mut bible_bytes: serde_json::Value =
            serde_json::from_slice(&fs::read(&bible_path).unwrap()).unwrap();
        show_bytes[0] = "show-nuevo".into();
        bible_bytes[0] = "biblia-nueva".into();
        fs::write(&show_path, serde_json::to_vec(&show_bytes).unwrap()).unwrap();
        fs::write(&bible_path, serde_json::to_vec(&bible_bytes).unwrap()).unwrap();

        assert_stale(
            request_show(&engine, SHOW, second.generation)
                .await
                .unwrap(),
            SHOW,
            second.generation,
        );
        assert_stale(
            request_bible(&engine, BIBLE, second.generation)
                .await
                .unwrap(),
            BIBLE,
            second.generation,
        );
        let third = list(&engine).await;
        assert!(
            request_show(&engine, "show-nuevo", third.generation)
                .await
                .unwrap()
                .is_ok()
        );
        assert!(
            request_bible(&engine, "biblia-nueva", third.generation)
                .await
                .unwrap()
                .is_ok()
        );
        fs::remove_file(show_path).unwrap();
        fs::remove_file(bible_path).unwrap();
        assert_stale(
            request_show(&engine, "show-nuevo", third.generation)
                .await
                .unwrap(),
            "show-nuevo",
            third.generation,
        );
        assert_stale(
            request_bible(&engine, "biblia-nueva", third.generation)
                .await
                .unwrap(),
            "biblia-nueva",
            third.generation,
        );
    });
}

#[test]
fn show_and_bible_share_the_busy_gate_and_the_next_open_succeeds() {
    let (_temp, root) = fixture();
    unique_ids(&root);
    runtime().block_on(async {
        let engine = open_root(&root).unwrap();
        let generation = list(&engine).await.generation;
        // En un runtime de un hilo, el actor ve ambas órdenes encoladas
        // antes de que el worker pueda publicar la primera respuesta.
        let show = request_show(&engine, SHOW, generation);
        let duplicate = request_show(&engine, SHOW, generation);
        let bible = request_bible(&engine, BIBLE, generation);
        assert!(matches!(duplicate.await.unwrap(), Err(EngineError::Busy)));
        assert!(matches!(bible.await.unwrap(), Err(EngineError::Busy)));
        assert!(show.await.unwrap().is_ok());
        let bible = request_bible(&engine, BIBLE, generation);
        let show = request_show(&engine, SHOW, generation);
        assert!(matches!(show.await.unwrap(), Err(EngineError::Busy)));
        assert!(bible.await.unwrap().is_ok());
    });
}

#[test]
fn validates_paths_and_leaves_missing_sections_empty_without_legacy_fallback() {
    let (temp, root) = fixture();
    let documents = Utf8PathBuf::from_path_buf(temp.path().join("Documents")).unwrap();
    fs::create_dir_all(documents.join("Bibles")).unwrap();
    fs::copy(
        root.join("Bibles").join(BIBLE_FILE),
        documents.join("Bibles").join(BIBLE_FILE),
    )
    .unwrap();
    for section in ["Shows", "Bibles", "Config"] {
        fs::remove_dir_all(root.join(section)).unwrap();
    }
    let file = root.join("un-archivo");
    fs::write(&file, b"").unwrap();

    assert!(matches!(
        open_root(&file),
        Err(EngineError::Root {
            kind: ErrorKind::NotADirectory,
            ..
        })
    ));
    assert!(matches!(
        open_root(&root.join("ausente")),
        Err(EngineError::Root {
            kind: ErrorKind::NotFound,
            ..
        })
    ));
    assert!(matches!(open_root(&root), Err(EngineError::NoRuntime)));

    runtime().block_on(async {
        assert!(matches!(
            open_root_with_documents(&root, Some(&file)),
            Err(EngineError::Root {
                kind: ErrorKind::NotADirectory,
                ..
            })
        ));
        let engine = open_root_with_documents(&root, Some(&documents)).unwrap();
        let catalog = list(&engine).await;
        assert!(catalog.shows.is_empty() && catalog.bibles.is_empty());
        assert!(matches!(
            request_bible(&engine, BIBLE, catalog.generation)
                .await
                .unwrap(),
            Err(EngineError::NotFound { .. })
        ));
        for section in ["Shows", "Bibles", "Config"] {
            assert!(!root.join(section).exists());
        }
    });
}

#[cfg(unix)]
#[test]
fn keeps_unreadable_files_in_catalog() {
    let (_temp, root) = fixture();
    std::os::unix::fs::symlink(
        root.join("target-ausente"),
        root.join("Shows/ilegible.show"),
    )
    .unwrap();
    runtime().block_on(async {
        let engine = open_root(&root).unwrap();
        let catalog = list(&engine).await;
        let row = catalog
            .shows
            .iter()
            .find(|entry| entry.path.file_name() == Some("ilegible.show"))
            .unwrap();
        assert!(row.id.is_none());
        assert!(has_warning(
            &row.warnings,
            WarningCode::Unreadable,
            "ilegible.show"
        ));
    });
}
