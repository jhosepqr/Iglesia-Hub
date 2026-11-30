use camino::Utf8Path;
use ih_core::{Command, Direction, EngineError, EngineHandle, Event, PreparedProject, Snapshot};
use std::fs;
use tempfile::TempDir;
use tokio::runtime::Builder;
use tokio::sync::{broadcast::error::TryRecvError, oneshot};

fn fixture() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("Config")).unwrap();
    fs::create_dir(root.join("Shows")).unwrap();
    fs::write(
        root.join("Config/projects.json"),
        r#"{"projects":{"culto":{"shows":[{"id":"a","layout":"directo"},{"id":"b","type":"show"},{"id":"no-existe.mp4","type":"video"},{"id":"c"}]}}}"#,
    )
    .unwrap();
    fs::write(
        root.join("Shows/a.show"),
        r#"["a",{"settings":{"activeLayout":"ensayo"},"slides":{"uno":{},"dos":{},"oculta":{}},"layouts":{"directo":{"slides":[{"id":"dos"},{"id":"oculta","disabled":true},{"id":"uno"}]},"ensayo":{"slides":[{"id":"oculta"}]}}}]"#,
    )
    .unwrap();
    fs::write(
        root.join("Shows/b.show"),
        r#"["b",{"settings":{"activeLayout":"directo"},"slides":{"antigua":{},"actual":{}},"layouts":{"ensayo":{"slides":[{"id":"antigua"}]},"directo":{"slides":[{"id":"actual"}]}}}]"#,
    )
    .unwrap();
    fs::write(root.join("Shows/c.show"), r#"["c",{"slides":{"fin":{}}}]"#).unwrap();
    dir
}

async fn snapshot(engine: &EngineHandle) -> Snapshot {
    let (reply, result) = oneshot::channel();
    engine.try_send(Command::RequestSnapshot { reply }).unwrap();
    result.await.unwrap()
}

#[test]
fn navega_layouts_y_pasa_por_video_sin_abrirlo() {
    let fixture = fixture();
    let project =
        PreparedProject::open(Utf8Path::from_path(fixture.path()).unwrap(), "culto").unwrap();
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let engine = EngineHandle::spawn();
            let mut events = engine.subscribe();
            let mut live = engine.live();
            engine.try_send(Command::OpenProject(project)).unwrap();
            let expected = [
                ("a", Some("dos"), 1),
                ("a", Some("uno"), 1),
                ("b", Some("actual"), 2),
                ("no-existe.mp4", None, 3),
                ("c", Some("fin"), 4),
            ];
            for (step, (id, slide, version)) in expected.into_iter().enumerate() {
                if step > 0 {
                    engine.try_send(Command::Advance(Direction::Next)).unwrap();
                }
                let state = snapshot(&engine).await;
                assert_eq!(state.version, version);
                assert_eq!(live.borrow_and_update().as_ref(), state.cue.as_ref());
                let cue = state.cue.unwrap();
                assert_eq!(cue.item_id, id);
                assert_eq!(cue.slide.as_ref().map(|slide| slide.id.as_str()), slide);
            }
            assert!(matches!(
                events.try_recv(),
                Ok(Event::ProjectOpened { version: 1, .. })
            ));
            for (index, version) in (1..=3).zip(2..=4) {
                assert_eq!(
                    events.try_recv(),
                    Ok(Event::ItemSelected { version, index })
                );
            }
            assert_eq!(events.try_recv(), Err(TryRecvError::Empty));

            engine.try_send(Command::Advance(Direction::Next)).unwrap();
            assert_eq!(snapshot(&engine).await.version, 4);
            engine
                .try_send(Command::Advance(Direction::Previous))
                .unwrap();
            assert_eq!(snapshot(&engine).await.cue.unwrap().kind, "video");

            let (reply, result) = oneshot::channel();
            engine
                .try_send(Command::SelectItem { index: 0, reply })
                .unwrap();
            assert_eq!(result.await.unwrap(), Ok(()));
            assert_eq!(live.borrow().as_ref().unwrap().item_id, "a");

            let (reply, result) = oneshot::channel();
            engine
                .try_send(Command::SelectItem { index: 99, reply })
                .unwrap();
            assert_eq!(result.await.unwrap(), Err(EngineError::ItemNotFound(99)));
        });
}

#[test]
fn el_snapshot_recupera_a_un_suscriptor_atrasado_sin_emitir_eventos() {
    let fixture = fixture();
    let path = Utf8Path::from_path(fixture.path()).unwrap();
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let engine = EngineHandle::spawn();
            let mut slow = engine.subscribe();
            let mut fast = engine.subscribe();
            let initial = snapshot(&engine).await;
            assert_eq!(initial.version, 0);
            for version in 1..=70 {
                engine
                    .try_send(Command::OpenProject(
                        PreparedProject::open(path, "culto").unwrap(),
                    ))
                    .unwrap();
                let state = snapshot(&engine).await;
                assert_eq!(state.version, version);
                assert_eq!(
                    fast.try_recv().unwrap(),
                    Event::ProjectOpened {
                        version,
                        id: "culto".to_owned()
                    }
                );
            }
            assert!(matches!(slow.try_recv(), Err(TryRecvError::Lagged(_))));
            assert_eq!(snapshot(&engine).await.version, 70);
            assert_eq!(fast.try_recv(), Err(TryRecvError::Empty));
        });
}

#[test]
fn la_cola_llena_devuelve_busy_sin_bloquear() {
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let engine = EngineHandle::spawn();
            for _ in 0..32 {
                engine.try_send(Command::Advance(Direction::Next)).unwrap();
            }
            assert_eq!(
                engine.try_send(Command::Advance(Direction::Next)),
                Err(EngineError::Busy)
            );
        });
}
