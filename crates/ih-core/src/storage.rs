//! Persistencia del motor. `save.ts:21-23,81-86,110-115` describe el
//! guardado de FreeShow. La cola FIFO conserva las solicitudes aceptadas.

use camino::{Utf8Path, Utf8PathBuf};
use ih_model::{
    Lenient, Presence, ProjectFile, Settings, Show, ShowFile, SyncedSettings, Timestamps,
};
use ih_store::{
    BackupError, BackupKind, BackupReport, DataRoot, DocumentEdit, LoadedShow, SaveError,
    SaveOutcome, ShowId, StoreError, cleanup_stale_temps, create_backup,
};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use tokio::sync::{mpsc, oneshot};

const CAPACITY: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("la biblioteca se abrió en solo lectura")]
    ReadOnly,
    #[error("la cola de guardado está cerrada")]
    Closed,
    #[error("el worker de guardado se detuvo por un pánico")]
    WorkerPanicked,
    #[error("una edición más reciente ya fue aceptada")]
    Superseded,
    #[error("el nombre se cambia con RenameShow")]
    UseRename,
    #[error(transparent)]
    Store(#[from] Box<StoreError>),
    #[error(transparent)]
    Save(#[from] Box<SaveError>),
    #[error(transparent)]
    Backup(#[from] BackupError),
}

pub enum StorageCommand {
    OpenShow(ShowId),
    ReloadShow(ShowId),
    EditShow {
        id: ShowId,
        revision: u64,
        show: Box<Show>,
        modified_at: u64,
    },
    SaveShow(ShowId),
    RenameShow {
        id: ShowId,
        revision: u64,
        name: String,
        modified_at: u64,
    },
    SaveProjects(Box<ProjectFile>),
    SaveSettings(Box<Settings>),
    SaveSyncedSettings(Box<SyncedSettings>),
    Backup {
        kind: BackupKind,
        user_data: Option<Utf8PathBuf>,
    },
}

#[derive(Debug)]
pub enum StorageReply {
    Show(Box<ShowFile>),
    Edited,
    Saved(SaveOutcome),
    Renamed(Utf8PathBuf),
    Backup(BackupReport),
}

#[derive(Clone)]
pub struct StorageHandle {
    commands: Option<mpsc::Sender<WriteOrder>>,
    root: Arc<DataRoot>,
    playback: PlaybackReads,
    failed: Arc<AtomicBool>,
}

type PlaybackReads = Arc<RwLock<HashMap<ShowId, PublishedShow>>>;

#[derive(Clone)]
struct PublishedShow {
    path: Utf8PathBuf,
    draft: Option<Arc<ShowFile>>,
}

pub struct StorageReceipt {
    reply: oneshot::Receiver<Result<StorageReply, StorageError>>,
    failed: Arc<AtomicBool>,
}

impl StorageReceipt {
    pub async fn wait(self) -> Result<StorageReply, StorageError> {
        self.reply.await.map_err(|_| worker_closed(&self.failed))?
    }
}

struct WriteOrder {
    command: StorageCommand,
    reply: oneshot::Sender<Result<StorageReply, StorageError>>,
}

fn worker_closed(failed: &AtomicBool) -> StorageError {
    if failed.load(Ordering::Acquire) {
        StorageError::WorkerPanicked
    } else {
        StorageError::Closed
    }
}

impl StorageHandle {
    pub(crate) fn spawn(root: DataRoot) -> Self {
        Self::spawn_with_backup(root, create_backup)
    }

    fn spawn_with_backup(
        root: DataRoot,
        backup: impl Fn(&Utf8Path, Option<&Utf8Path>, BackupKind) -> Result<BackupReport, BackupError>
        + Send
        + 'static,
    ) -> Self {
        let (commands, mut receiver) = mpsc::channel::<WriteOrder>(CAPACITY);
        let root = Arc::new(root);
        let playback = PlaybackReads::default();
        let failed = Arc::new(AtomicBool::new(false));
        let mut state = Storage::new(root.clone(), playback.clone());
        let worker_failed = failed.clone();
        std::thread::spawn(move || {
            if let Err(error) = cleanup_stale_temps(state.root.path()) {
                eprintln!("No se pudieron limpiar todos los temporales de guardado: {error}");
            }
            while let Some(WriteOrder { command, reply }) = receiver.blocking_recv() {
                match catch_unwind(AssertUnwindSafe(|| state.apply(command, &backup))) {
                    Ok(result) => {
                        let _ = reply.send(result);
                    }
                    Err(_) => {
                        // El hook del pánico registra su causa. No se reutiliza
                        // el estado del escritor después de un fallo inesperado.
                        worker_failed.store(true, Ordering::Release);
                        let _ = reply.send(Err(StorageError::WorkerPanicked));
                        break;
                    }
                }
            }
        });
        Self {
            commands: Some(commands),
            root,
            playback,
            failed,
        }
    }

    pub(crate) fn read_only(root: DataRoot) -> Self {
        Self {
            commands: None,
            root: Arc::new(root),
            playback: PlaybackReads::default(),
            failed: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(crate) fn root(&self) -> Arc<DataRoot> {
        Arc::clone(&self.root)
    }

    /// Espera espacio en la cola y devuelve el recibo de una orden aceptada.
    /// Soltar el recibo no cancela la orden. El worker procesa el disco en FIFO.
    pub async fn enqueue(&self, command: StorageCommand) -> Result<StorageReceipt, StorageError> {
        let (reply, receipt) = oneshot::channel();
        self.commands
            .as_ref()
            .ok_or(StorageError::ReadOnly)?
            .send(WriteOrder { command, reply })
            .await
            .map_err(|_| worker_closed(&self.failed))?;
        Ok(StorageReceipt {
            reply: receipt,
            failed: self.failed.clone(),
        })
    }

    pub(crate) async fn load_show(
        &self,
        id: ShowId,
        generation: u64,
    ) -> Result<LoadedShow, crate::EngineError> {
        let published = self
            .playback
            .read()
            .expect("índice de lectura")
            .get(&id)
            .cloned();
        let root = self.root();
        let read_only = self.commands.is_none();
        // Ni las lecturas de disco ni el clon del show conservan el lock.
        tokio::task::spawn_blocking(move || {
            match published {
                Some(PublishedShow {
                    draft: Some(file), ..
                }) => Ok(LoadedShow {
                    file: (*file).clone(),
                    compat: None,
                }),
                Some(PublishedShow { path, draft: None }) => DataRoot::load_show_at(&id, &path),
                None if read_only => root.load_show(&id),
                None => root.load_show_for_playback(&id),
            }
            .map_err(|error| crate::library::load_error(&error, id.as_str(), generation))
        })
        .await
        .map_err(crate::EngineError::worker_error)?
    }
}

struct Storage {
    root: Arc<DataRoot>,
    playback: PlaybackReads,
    shows: HashMap<ShowId, ShowEdit>,
    projects: Option<DocumentEdit<ProjectFile>>,
    settings: Option<DocumentEdit<Settings>>,
    synced_settings: Option<DocumentEdit<SyncedSettings>>,
}

impl Storage {
    fn new(root: Arc<DataRoot>, playback: PlaybackReads) -> Self {
        Self {
            root,
            playback,
            shows: HashMap::new(),
            projects: None,
            settings: None,
            synced_settings: None,
        }
    }

    fn show(&mut self, id: ShowId) -> Result<&mut ShowEdit, StorageError> {
        use std::collections::hash_map::Entry;
        match self.shows.entry(id) {
            Entry::Occupied(entry) => Ok(entry.into_mut()),
            Entry::Vacant(entry) => {
                let document = self.root.edit_show(entry.key()).map_err(Box::new)?;
                Ok(entry.insert(ShowEdit {
                    revision: None,
                    document,
                }))
            }
        }
    }

    fn apply(
        &mut self,
        command: StorageCommand,
        backup: &impl Fn(&Utf8Path, Option<&Utf8Path>, BackupKind) -> Result<BackupReport, BackupError>,
    ) -> Result<StorageReply, StorageError> {
        let playback = self.playback.clone();
        match command {
            StorageCommand::OpenShow(id) => {
                let root = self.root.clone();
                let file = match self.show(id.clone()) {
                    Ok(edit) => edit.document.value.clone(),
                    Err(StorageError::Save(error)) if matches!(&*error, SaveError::Store(error) if matches!(&**error, StoreError::DuplicateShowId { .. })) => {
                        root.load_show_for_playback(&id).map_err(Box::new)?.file
                    }
                    Err(error) => return Err(error),
                };
                Ok(StorageReply::Show(Box::new(file)))
            }
            StorageCommand::ReloadShow(id) => {
                let edit = self.show(id.clone())?;
                edit.document.reload().map_err(Box::new)?;
                publish(&playback, id, edit, false);
                Ok(StorageReply::Show(Box::new(edit.document.value.clone())))
            }
            StorageCommand::EditShow {
                id,
                revision,
                show,
                modified_at,
            } => {
                let edit = self.show(id.clone())?;
                edit.check_revision(revision)?;
                if edit.document.value.show.name != show.name {
                    return Err(StorageError::UseRename);
                }
                let mut show = *show;
                if edit.document.value.show != show {
                    mark_modified(&mut show, modified_at);
                    edit.document.value.show = show;
                    publish(&playback, id, edit, true);
                }
                edit.revision = Some(revision);
                Ok(StorageReply::Edited)
            }
            StorageCommand::SaveShow(id) => {
                let edit = self.show(id.clone())?;
                let outcome = edit.document.save().map_err(Box::new)?;
                publish(&playback, id, edit, false);
                Ok(StorageReply::Saved(outcome))
            }
            StorageCommand::RenameShow {
                id,
                revision,
                name,
                modified_at,
            } => {
                let edit = self.show(id.clone())?;
                edit.check_revision(revision)?;
                let mut value = edit.document.value.clone();
                let new_name = Presence::Value(Lenient::Valid(name.clone()));
                if value.show.name != new_name {
                    value.show.name = new_name;
                    mark_modified(&mut value.show, modified_at);
                }
                // La entrada física puede moverse mientras Programa abre el show.
                let before = playback
                    .read()
                    .expect("índice de lectura")
                    .get(&id)
                    .cloned();
                publish(&playback, id.clone(), edit, true);
                let result = edit.document.rename(&name, value);
                match &result {
                    Ok(_) => {
                        edit.revision = Some(revision);
                        publish(&playback, id, edit, false);
                    }
                    Err(SaveError::RenameContent { .. } | SaveError::DirectorySync { .. }) => {
                        edit.revision = Some(revision);
                        publish(&playback, id, edit, true);
                    }
                    Err(_) => {
                        let mut reads = playback.write().expect("índice de lectura");
                        if let Some(before) = before {
                            reads.insert(id, before);
                        } else {
                            reads.remove(&id);
                        }
                    }
                }
                Ok(StorageReply::Renamed(result.map_err(Box::new)?))
            }
            StorageCommand::SaveProjects(value) => {
                save_config(&mut self.projects, *value, || self.root.edit_projects())
            }
            StorageCommand::SaveSettings(value) => {
                save_config(&mut self.settings, *value, || self.root.edit_settings())
            }
            StorageCommand::SaveSyncedSettings(value) => {
                save_config(&mut self.synced_settings, *value, || {
                    self.root.edit_synced_settings()
                })
            }
            StorageCommand::Backup { kind, user_data } => Ok(StorageReply::Backup(backup(
                self.root.path(),
                user_data.as_deref(),
                kind,
            )?)),
        }
    }
}

fn publish(reads: &PlaybackReads, id: ShowId, edit: &ShowEdit, draft: bool) {
    let show = PublishedShow {
        path: edit.document.path().to_owned(),
        draft: draft.then(|| Arc::new(edit.document.value.clone())),
    };
    reads.write().expect("índice de lectura").insert(id, show);
}

fn save_config<T: PartialEq>(
    slot: &mut Option<DocumentEdit<T>>,
    value: T,
    open: impl FnOnce() -> Result<DocumentEdit<T>, SaveError>,
) -> Result<StorageReply, StorageError> {
    if slot.is_none() {
        *slot = Some(open().map_err(Box::new)?);
    }
    let document = slot.as_mut().expect("la sesión se abrió arriba");
    document.value = value;
    Ok(StorageReply::Saved(document.save().map_err(Box::new)?))
}

struct ShowEdit {
    revision: Option<u64>,
    document: DocumentEdit<ShowFile>,
}

impl ShowEdit {
    fn check_revision(&self, revision: u64) -> Result<(), StorageError> {
        if self.revision.is_some_and(|current| revision <= current) {
            return Err(StorageError::Superseded);
        }
        Ok(())
    }
}

fn mark_modified(show: &mut Show, at: u64) {
    // history.ts:61 y shows.ts:9-12: la modificación pertenece al edit.
    let timestamps = show
        .timestamps
        .typed()
        .cloned()
        .unwrap_or_else(|| Timestamps {
            created: Presence::Value(Lenient::Valid(at)),
            used: Presence::Null,
            ..Timestamps::default()
        });
    show.timestamps = Presence::Value(Lenient::Valid(Timestamps {
        modified: Presence::Value(Lenient::Valid(at)),
        ..timestamps
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use camino::Utf8Path;
    use std::{fs, sync::Mutex, time::Duration};

    #[test]
    fn un_panico_del_worker_se_distingue_de_un_cierre_normal() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let storage =
            StorageHandle::spawn_with_backup(ih_store::open_root(root).unwrap(), |_, _, _| {
                panic!("pánico simulado en backup");
            });
        let command = || StorageCommand::Backup {
            kind: BackupKind::Manual,
            user_data: None,
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            let accepted = storage.enqueue(command()).await.unwrap();
            assert!(matches!(
                accepted.wait().await,
                Err(StorageError::WorkerPanicked)
            ));
            match storage.enqueue(command()).await {
                Ok(queued) => assert!(matches!(
                    queued.wait().await,
                    Err(StorageError::WorkerPanicked)
                )),
                Err(error) => assert!(matches!(error, StorageError::WorkerPanicked)),
            }
        });
    }

    #[test]
    fn programa_lee_el_borrador_y_otro_show_mientras_el_backup_esta_en_curso() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let shows = root.join("Shows");
        fs::create_dir(&shows).unwrap();
        fs::write(
            shows.join("Borrador.show"),
            br#"["draft",{"name":"Borrador","private":false}]"#,
        )
        .unwrap();
        fs::write(shows.join("Otro.show"), br#"["cold",{"name":"Otro"}]"#).unwrap();

        let (started, ready) = oneshot::channel();
        let (release, finish) = std::sync::mpsc::channel();
        let started = Mutex::new(Some(started));
        let finish = Mutex::new(finish);
        let completed = Arc::new(AtomicBool::new(false));
        let done = completed.clone();
        let storage = StorageHandle::spawn_with_backup(
            ih_store::open_root(root).unwrap(),
            move |root, profile, kind| {
                started.lock().unwrap().take().unwrap().send(()).unwrap();
                let _ = finish.lock().unwrap().recv_timeout(Duration::from_secs(5));
                let result = create_backup(root, profile, kind);
                done.store(true, Ordering::Release);
                result
            },
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            let engine = crate::spawn_with_storage(storage.clone());
            let id = ShowId::new("draft").unwrap();
            let opened = storage
                .enqueue(StorageCommand::OpenShow(id.clone()))
                .await
                .unwrap()
                .wait()
                .await
                .unwrap();
            let StorageReply::Show(file) = opened else {
                panic!("falta el show")
            };
            let mut show = file.show;
            show.private = Presence::Value(Lenient::Valid(true));
            storage
                .enqueue(StorageCommand::EditShow {
                    id: id.clone(),
                    revision: 1,
                    show: Box::new(show),
                    modified_at: 17,
                })
                .await
                .unwrap()
                .wait()
                .await
                .unwrap();

            let backup = storage
                .enqueue(StorageCommand::Backup {
                    kind: BackupKind::Manual,
                    user_data: None,
                })
                .await
                .unwrap();
            ready.await.unwrap();
            for id in [id, ShowId::new("cold").unwrap()] {
                let (reply, receipt) = oneshot::channel();
                engine
                    .try_send(crate::Command::OpenShow {
                        id: crate::ShowId(id.clone()),
                        generation: 1,
                        reply,
                    })
                    .unwrap();
                let opened = receipt.await.unwrap().unwrap();
                assert!(
                    !completed.load(Ordering::Acquire),
                    "Programa esperó a que terminara el backup"
                );
                if id.as_str() == "draft" {
                    assert_eq!(opened.loaded.file.show.private.typed(), Some(&true));
                    assert_eq!(
                        opened
                            .loaded
                            .file
                            .show
                            .timestamps
                            .typed()
                            .unwrap()
                            .modified
                            .typed(),
                        Some(&17)
                    );
                    assert_eq!(
                        fs::read(shows.join("Borrador.show")).unwrap(),
                        br#"["draft",{"name":"Borrador","private":false}]"#
                    );
                }
            }
            release.send(()).unwrap();
            assert!(matches!(
                backup.wait().await.unwrap(),
                StorageReply::Backup(_)
            ));
        });
    }
}
