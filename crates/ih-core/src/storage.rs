//! Persistencia del motor. `save.ts:21-23,81-86,110-115` describe el
//! guardado de FreeShow. La cola FIFO conserva las solicitudes aceptadas.

use camino::Utf8PathBuf;
use ih_model::{
    Lenient, Presence, ProjectFile, Settings, Show, ShowFile, SyncedSettings, Timestamps,
};
use ih_store::{
    BackupError, BackupKind, DataRoot, DocumentEdit, LoadedShow, SaveError, SaveOutcome, ShowId,
    StoreError, cleanup_stale_temps, create_backup,
};
use std::collections::HashMap;
use tokio::sync::{mpsc, oneshot};

const CAPACITY: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("la cola de guardado está cerrada")]
    Closed,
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
    Backup(Utf8PathBuf),
}

#[derive(Clone)]
pub struct StorageHandle {
    commands: mpsc::Sender<Message>,
}

pub struct StorageReceipt(oneshot::Receiver<Result<StorageReply, StorageError>>);

impl StorageReceipt {
    pub async fn wait(self) -> Result<StorageReply, StorageError> {
        self.0.await.map_err(|_| StorageError::Closed)?
    }
}

enum Message {
    Command(
        StorageCommand,
        oneshot::Sender<Result<StorageReply, StorageError>>,
    ),
    Load(ShowId, oneshot::Sender<Result<LoadedShow, Box<StoreError>>>),
}

impl StorageHandle {
    pub(crate) fn spawn(root: DataRoot) -> Self {
        let (commands, mut receiver) = mpsc::channel(CAPACITY);
        std::thread::spawn(move || {
            if let Err(error) = cleanup_stale_temps(root.path()) {
                eprintln!("No se pudieron limpiar todos los temporales de guardado: {error}");
            }
            let mut state = Storage::new(root);
            while let Some(message) = receiver.blocking_recv() {
                match message {
                    Message::Command(command, reply) => {
                        let _ = reply.send(state.apply(command));
                    }
                    Message::Load(id, reply) => {
                        let _ = reply.send(state.root.load_show(&id).map_err(Box::new));
                    }
                }
            }
        });
        Self { commands }
    }

    /// Espera espacio en la cola y devuelve el recibo de una orden aceptada.
    /// Soltar el recibo no cancela la orden. El worker procesa el disco en FIFO.
    pub async fn enqueue(&self, command: StorageCommand) -> Result<StorageReceipt, StorageError> {
        let (reply, receipt) = oneshot::channel();
        self.commands
            .send(Message::Command(command, reply))
            .await
            .map_err(|_| StorageError::Closed)?;
        Ok(StorageReceipt(receipt))
    }

    pub(crate) async fn load_show(&self, id: ShowId) -> Result<LoadedShow, crate::EngineError> {
        let (reply, receipt) = oneshot::channel();
        self.commands
            .send(Message::Load(id, reply))
            .await
            .map_err(|_| crate::EngineError::Closed)?;
        Ok(receipt.await.map_err(|_| crate::EngineError::Closed)??)
    }
}

struct Storage {
    root: DataRoot,
    shows: HashMap<ShowId, ShowEdit>,
    projects: Option<DocumentEdit<ProjectFile>>,
    settings: Option<DocumentEdit<Settings>>,
    synced_settings: Option<DocumentEdit<SyncedSettings>>,
}

impl Storage {
    fn new(root: DataRoot) -> Self {
        Self {
            root,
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

    fn apply(&mut self, command: StorageCommand) -> Result<StorageReply, StorageError> {
        match command {
            StorageCommand::OpenShow(id) => Ok(StorageReply::Show(Box::new(
                self.show(id)?.document.value.clone(),
            ))),
            StorageCommand::EditShow {
                id,
                revision,
                show,
                modified_at,
            } => {
                let edit = self.show(id)?;
                edit.check_revision(revision)?;
                if edit.document.value.show.name != show.name {
                    return Err(StorageError::UseRename);
                }
                let mut show = *show;
                if edit.document.value.show != show {
                    mark_modified(&mut show, modified_at);
                    edit.document.value.show = show;
                }
                edit.revision = Some(revision);
                Ok(StorageReply::Edited)
            }
            StorageCommand::SaveShow(id) => Ok(StorageReply::Saved(
                self.show(id)?.document.save().map_err(Box::new)?,
            )),
            StorageCommand::RenameShow {
                id,
                revision,
                name,
                modified_at,
            } => {
                let root_path = self.root.path().to_owned();
                let edit = self.show(id)?;
                edit.check_revision(revision)?;
                let mut value = edit.document.value.clone();
                let new_name = Presence::Value(Lenient::Valid(name.clone()));
                if value.show.name != new_name {
                    value.show.name = new_name;
                    mark_modified(&mut value.show, modified_at);
                }
                let result = edit.document.rename(&name, value);
                // Si falló solo la sincronización final, la nueva ruta ya fue publicada.
                if result.is_ok() || matches!(&result, Err(SaveError::DirectorySync { .. })) {
                    edit.revision = Some(revision);
                    self.root = ih_store::open_root(&root_path).map_err(Box::new)?;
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
            StorageCommand::Backup { kind, user_data } => Ok(StorageReply::Backup(create_backup(
                self.root.path(),
                user_data.as_deref(),
                kind,
            )?)),
        }
    }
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
