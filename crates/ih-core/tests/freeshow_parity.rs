use camino::Utf8PathBuf;
use ih_core::{Change, Command, EngineError, EngineHandle, ProgramSlide, ShowId, Snapshot, spawn};
use ih_store::open_root;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use tokio::sync::oneshot;

fn hash_tree(path: &Path) -> [u8; 32] {
    fn visit(path: &Path, prefix: &str, hash: &mut Sha256) {
        let mut files = Vec::new();
        let mut dirs = Vec::new();
        for entry in fs::read_dir(path).expect("listar fixture") {
            let entry = entry.expect("entrada");
            let name = entry.file_name().into_string().expect("nombre UTF-8");
            if entry.file_type().expect("tipo").is_dir() {
                dirs.push(name);
            } else {
                files.push(name);
            }
        }
        files.sort();
        dirs.sort();
        for file in files {
            hash.update(format!("{prefix}{file}\0"));
            hash.update(fs::read(path.join(&file)).expect("bytes del fixture"));
            hash.update(b"\0");
        }
        for dir in dirs {
            visit(&path.join(&dir), &format!("{prefix}{dir}/"), hash);
        }
    }

    let mut hash = Sha256::new();
    visit(path, "", &mut hash);
    hash.finalize().into()
}

async fn snapshot(engine: &EngineHandle) -> Snapshot {
    let (reply, response) = oneshot::channel();
    engine
        .try_send(Command::RequestSnapshot { reply })
        .expect("pedir snapshot");
    response.await.expect("snapshot del motor")
}

fn program_json(program: Option<&ProgramSlide>) -> Value {
    let Some(program) = program else {
        return Value::Null;
    };
    let mut result = json!({
        "id": program.id.as_str(),
        "layout": program.layout,
        "index": program.index,
    });
    if let Some(line) = program.line {
        result["line"] = json!(line);
    }
    if let Some(reveal_count) = program.reveal_count {
        result["revealCount"] = json!(reveal_count);
    }
    if program.item_click_reveal {
        result["itemClickReveal"] = json!(true);
    }
    result
}

#[test]
fn abrir_listar_navegar_y_enviar_coincide_con_freeshow() {
    let expected: Value =
        serde_json::from_str(include_str!("fixtures/show.json")).expect("referencia");
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../qa-fixtures/freeshow-real/FreeShow");
    let fixture_before = hash_tree(&fixture);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("Tokio");

    for test in expected["shows"].as_array().expect("presentaciones") {
        let name = test["name"].as_str().expect("nombre");
        let id = ShowId::new(test["id"].as_str().expect("id")).expect("id válido");
        let temp = tempfile::tempdir().expect("carpeta temporal");
        let root = Utf8PathBuf::from_path_buf(temp.path().to_owned()).expect("UTF-8");
        let shows = root.join("Shows");
        fs::create_dir(&shows).expect("crear Shows");
        // Cada archivo se copia sin cambios. Los alias del fixture tienen ids
        // duplicados y su tratamiento ya se prueba en ih-store.
        let filename = format!("{name}.show");
        fs::copy(fixture.join("Shows").join(&filename), shows.join(&filename))
            .expect("copiar show");
        let before = hash_tree(root.as_std_path());

        runtime.block_on(async {
            let engine = spawn(open_root(&root).expect("abrir raíz"));
            let mut events = engine.subscribe();
            let mut current = snapshot(&engine).await;
            assert_eq!(current.version, 0);
            let (reply, response) = oneshot::channel();
            engine
                .try_send(Command::OpenShow {
                    id: id.clone(),
                    generation: 1,
                    reply,
                })
                .expect("abrir show");
            let opened = response.await.expect("respuesta").expect("show cargado");
            assert_eq!(opened.id(), &id);
            assert_eq!(
                opened.loaded.file.show.name.typed().map(String::as_str),
                Some(name)
            );
            assert_eq!(opened.active_layout(), test["activeLayout"]);
            let slides: Vec<_> = opened
                .slides()
                .map(|slide| {
                    json!({
                        "id": slide.id,
                        "index": slide.index,
                        "parentId": slide.parent_id,
                        "lines": slide.lines,
                    })
                })
                .collect();
            assert_eq!(json!(slides), test["slides"], "{name}");
            let opened_event = events.try_recv().expect("evento de apertura");
            assert_eq!(opened_event.version, 1);
            assert_eq!(opened_event.change, Change::ShowOpened(id.clone()));
            current = snapshot(&engine).await;

            for step in test["events"].as_array().expect("comandos de referencia") {
                let action = step["command"].as_str().expect("comando");
                let command = match action {
                    "open" => None,
                    "start" => Some(Command::StartShow),
                    "next" => Some(Command::NextSlide),
                    "previous" => Some(Command::PreviousSlide),
                    _ => panic!("comando de referencia desconocido: {action}"),
                };
                if let Some(command) = command {
                    engine.try_send(command).expect("enviar comando");
                    let updated = snapshot(&engine).await;
                    if updated.program != current.program {
                        let event = events.try_recv().expect("evento de Programa");
                        assert_eq!(event.version, current.version + 1);
                        assert_eq!(updated.version, event.version);
                        assert_eq!(
                            event.change,
                            Change::ProgramChanged(updated.program.clone().unwrap())
                        );
                    } else {
                        assert_eq!(updated.version, current.version);
                    }
                    assert!(events.try_recv().is_err());
                    current = updated;
                }
                assert_eq!(
                    program_json(current.program.as_ref()),
                    step["program"],
                    "{name}: {action}"
                );
            }

            let missing = ShowId::new("no-existe").unwrap();
            let (reply, response) = oneshot::channel();
            engine
                .try_send(Command::OpenShow {
                    id: missing,
                    generation: 1,
                    reply,
                })
                .unwrap();
            assert!(matches!(
                response.await.unwrap(),
                Err(EngineError::NotFound { id }) if id == "no-existe"
            ));
            let after_failure = snapshot(&engine).await;
            assert_eq!(after_failure.version, current.version);
            assert_eq!(after_failure.selected.unwrap().id(), &id);
            assert_eq!(after_failure.program, current.program);
            assert!(events.try_recv().is_err());
        });

        assert_eq!(
            hash_tree(root.as_std_path()),
            before,
            "{name}: se escribió en disco"
        );
    }

    assert_eq!(hash_tree(&fixture), fixture_before);
}

#[test]
fn abrir_otro_show_conserva_programa_hasta_avanzar() {
    let expected: Value =
        serde_json::from_str(include_str!("fixtures/show.json")).expect("referencia");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../qa-fixtures/freeshow-real/FreeShow/Shows");
    let temp = tempfile::tempdir().expect("carpeta temporal");
    let root = Utf8PathBuf::from_path_buf(temp.path().to_owned()).expect("UTF-8");
    let shows = root.join("Shows");
    fs::create_dir(&shows).expect("crear Shows");
    for filename in ["Welcome.show", "CANCIÓN ALELUYA.show"] {
        fs::copy(fixture.join(filename), shows.join(filename)).expect("copiar show");
    }
    let before = hash_tree(root.as_std_path());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("Tokio");

    runtime.block_on(async {
        let engine = spawn(open_root(&root).expect("abrir raíz"));
        let welcome = ShowId::new("default").unwrap();
        let song = ShowId::new("9b64796815f").unwrap();
        for id in [&welcome, &song] {
            let (reply, response) = oneshot::channel();
            engine
                .try_send(Command::OpenShow {
                    id: id.clone(),
                    generation: 1,
                    reply,
                })
                .unwrap();
            response.await.unwrap().unwrap();
            if id == &welcome {
                engine.try_send(Command::StartShow).unwrap();
            }
        }

        let after_open = snapshot(&engine).await;
        let switching = &expected["switching"];
        assert_eq!(after_open.selected.unwrap().id(), &song);
        assert_eq!(after_open.program_show.unwrap().id(), &welcome);
        assert_eq!(
            program_json(after_open.program.as_ref()),
            switching["afterOpen"]
        );

        engine.try_send(Command::NextSlide).unwrap();
        let after_advance = snapshot(&engine).await;
        assert_eq!(after_advance.program_show.unwrap().id(), &song);
        assert_eq!(
            program_json(after_advance.program.as_ref()),
            switching["afterAdvance"]
        );
    });

    assert_eq!(hash_tree(root.as_std_path()), before);
}
