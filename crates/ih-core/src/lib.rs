//! Motor para presentaciones de FreeShow (ChurchApps, GPL-3.0).
//!
//! Funciones de origen en FreeShow c8ec93ae:
//! - `src/electron/IPC/responsesMain.ts:348`, `loadShow`.
//! - `src/frontend/components/helpers/show.ts:69,418`, `openShow` y `getLayoutRef`.
//! - `src/frontend/components/helpers/shows.ts:393`, referencias del layout.
//! - `src/frontend/components/edit/scripts/textStyle.ts:343`, `getLineText`.
//! - `src/frontend/components/helpers/showActions.ts:561`, `startShow`.
//! - `src/frontend/components/helpers/OutputHelper.ts:29,339,374,510`,
//!   avance, retroceso y publicación de un show en una salida.
//! - `src/frontend/components/helpers/output.ts:146`, `setOutput("slide", ...)`.
//!
//! Esta etapa cubre un Programa de texto con estilo predeterminado, sin proyecto.

mod library;
mod playback;
mod storage;

pub use library::{
    BibleBook, BibleChapter, BibleEntry, BibleId, BibleVerse, Catalog, OpenedBible, ShowEntry,
    ShowId, Warning, WarningCode,
};
pub use playback::{OpenedShow, ProgramSlide, ShowContent, SlideSummary};
pub use storage::{StorageCommand, StorageError, StorageHandle, StorageReceipt, StorageReply};

use camino::{Utf8Path, Utf8PathBuf};
use ih_store::DataRoot;
use std::{io, sync::Arc};
use tokio::sync::{broadcast, mpsc, oneshot};

const QUEUE_CAPACITY: usize = 256;

#[derive(Debug, Clone, thiserror::Error)]
pub enum EngineError {
    #[error("el motor está ocupado")]
    Busy,
    #[error("el motor está cerrado")]
    Closed,
    #[error("abrir la biblioteca necesita un runtime Tokio activo")]
    NoRuntime,
    #[error("no se pudo abrir la carpeta {path}: {detail}")]
    Root {
        path: Utf8PathBuf,
        kind: io::ErrorKind,
        detail: String,
    },
    #[error("la tarea de lectura terminó inesperadamente: {detail}")]
    LoadWorker { detail: String },
    #[error("no está la entrada con ID {id}")]
    NotFound { id: String },
    #[error("la entrada {id:?} cambió (generación actual {current_generation})")]
    Stale { id: String, current_generation: u64 },
    #[error("no se pudo leer la biblioteca: {detail}")]
    Read { detail: String },
}

impl EngineError {
    fn stale(id: &str, current_generation: u64) -> Self {
        Self::Stale {
            id: id.to_owned(),
            current_generation,
        }
    }

    fn read_error(error: &impl std::fmt::Display) -> Self {
        Self::Read {
            detail: error.to_string(),
        }
    }

    fn worker_error(error: tokio::task::JoinError) -> Self {
        Self::LoadWorker {
            detail: error.to_string(),
        }
    }

    fn root_error(path: &Utf8Path, error: io::Error) -> Self {
        Self::Root {
            path: path.to_owned(),
            kind: error.kind(),
            detail: error.to_string(),
        }
    }
}

/// Estado observable. `selected` es el show de trabajo y Programa conserva
/// su propia posición aunque el operador abra otro show.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub version: u64,
    pub selected: Option<Arc<OpenedShow>>,
    pub program: Option<ProgramSlide>,
    pub program_show: Option<Arc<OpenedShow>>,
}

pub enum Command {
    ListLibrary {
        reply: oneshot::Sender<Result<Catalog, EngineError>>,
    },
    OpenShow {
        id: ShowId,
        generation: u64,
        reply: oneshot::Sender<Result<Arc<OpenedShow>, EngineError>>,
    },
    OpenBible {
        id: BibleId,
        generation: u64,
        reply: oneshot::Sender<Result<Arc<OpenedBible>, EngineError>>,
    },
    RequestSnapshot {
        reply: oneshot::Sender<Snapshot>,
    },
    StartShow,
    NextSlide,
    PreviousSlide,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub version: u64,
    pub change: Change,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    LibraryListed(Catalog),
    ShowOpened(ShowId),
    ProgramChanged(ProgramSlide),
}

#[derive(Clone)]
pub struct EngineHandle {
    commands: mpsc::Sender<Message>,
    events: broadcast::Sender<Event>,
    storage: Option<StorageHandle>,
}

impl EngineHandle {
    pub fn try_send(&self, command: Command) -> Result<(), EngineError> {
        self.commands
            .try_send(Message::Command(command))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => EngineError::Busy,
                mpsc::error::TrySendError::Closed(_) => EngineError::Closed,
            })
    }

    /// Cola de escritura para motores iniciados con `spawn(DataRoot)`.
    pub fn storage(&self) -> Option<&StorageHandle> {
        self.storage.as_ref()
    }

    /// Suscribirse antes de pedir el primer catálogo o snapshot.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }
}

/// Valida la raíz y arranca un motor de solo lectura. El primer
/// `ListLibrary` hace el escaneo. Requiere un runtime Tokio activo.
pub fn open_root(path: &Utf8Path) -> Result<EngineHandle, EngineError> {
    open_root_with_documents(path, None)
}

/// También valida Documents cuando se proporciona. El índice de la biblioteca
/// usa la raíz solicitada y no busca Biblias en Documents/Bibles.
pub fn open_root_with_documents(
    path: &Utf8Path,
    documents: Option<&Utf8Path>,
) -> Result<EngineHandle, EngineError> {
    validate_directory(path)?;
    if let Some(documents) = documents {
        validate_directory(documents)?;
    }
    let absolute =
        std::path::absolute(path).map_err(|error| EngineError::root_error(path, error))?;
    let absolute = Utf8PathBuf::from_path_buf(absolute).map_err(|_| {
        EngineError::root_error(path, io::Error::other("la ruta absoluta no es UTF-8"))
    })?;
    tokio::runtime::Handle::try_current().map_err(|_| EngineError::NoRuntime)?;
    Ok(start(absolute, None))
}

fn validate_directory(path: &Utf8Path) -> Result<(), EngineError> {
    let metadata = std::fs::metadata(path).map_err(|error| EngineError::root_error(path, error))?;
    if !metadata.is_dir() {
        return Err(EngineError::root_error(
            path,
            io::Error::from(io::ErrorKind::NotADirectory),
        ));
    }
    Ok(())
}

/// Arranca el motor histórico con un índice ya cargado (generación 1) y
/// la cola de escritura de `ih-core`. La UI de lectura usa `open_root`.
pub fn spawn(root: DataRoot) -> EngineHandle {
    spawn_with_storage(StorageHandle::spawn(root))
}

fn spawn_with_storage(storage: StorageHandle) -> EngineHandle {
    let path = storage.root().path().to_owned();
    start(path, Some(storage))
}

fn start(path: Utf8PathBuf, storage: Option<StorageHandle>) -> EngineHandle {
    let (commands, receiver) = mpsc::channel(QUEUE_CAPACITY);
    let (events, _) = broadcast::channel(QUEUE_CAPACITY);
    tokio::spawn(run(
        path,
        storage.clone(),
        receiver,
        commands.downgrade(),
        events.clone(),
    ));
    EngineHandle {
        commands,
        events,
        storage,
    }
}

type Reply<T> = oneshot::Sender<Result<T, EngineError>>;

struct Loaded<T> {
    id: String,
    generation: u64,
    result: Result<Arc<T>, EngineError>,
    reply: Reply<Arc<T>>,
}

impl<T> Loaded<T> {
    fn current(self, generation: u64) -> (Reply<Arc<T>>, Result<Arc<T>, EngineError>) {
        let result = if self.generation == generation {
            self.result
        } else {
            Err(EngineError::stale(&self.id, generation))
        };
        (self.reply, result)
    }
}

enum Message {
    Command(Command),
    Listed(Result<(StorageHandle, Catalog), EngineError>),
    ShowLoaded(Loaded<OpenedShow>),
    BibleLoaded(Loaded<OpenedBible>),
}

async fn run(
    path: Utf8PathBuf,
    mut storage: Option<StorageHandle>,
    mut receiver: mpsc::Receiver<Message>,
    sender: mpsc::WeakSender<Message>,
    events: broadcast::Sender<Event>,
) {
    let mut state = playback::Playback::default();
    let mut generation = u64::from(storage.is_some());
    let mut listing: Vec<Reply<Catalog>> = Vec::new();
    let mut loading = false;
    let mut version = 0;
    while let Some(message) = receiver.recv().await {
        let change = match message {
            Message::Command(Command::ListLibrary { reply }) => {
                if listing.len() == QUEUE_CAPACITY {
                    let _ = reply.send(Err(EngineError::Busy));
                } else {
                    if listing.is_empty() {
                        list_library(path.clone(), generation + 1, sender.clone());
                    }
                    listing.push(reply);
                }
                None
            }
            Message::Listed(result) => match result {
                Ok((indexed, catalog)) => {
                    generation = catalog.generation;
                    storage = Some(indexed);
                    publish(
                        &events,
                        &mut version,
                        Change::LibraryListed(catalog.clone()),
                    );
                    for reply in listing.drain(..) {
                        let _ = reply.send(Ok(catalog.clone()));
                    }
                    None
                }
                Err(error) => {
                    for reply in listing.drain(..) {
                        let _ = reply.send(Err(error.clone()));
                    }
                    None
                }
            },
            Message::Command(Command::OpenShow {
                id,
                generation: requested,
                reply,
            }) => {
                match admit_open(&storage, loading, id.as_str(), requested, generation) {
                    Ok(storage) => {
                        loading = true;
                        load_show(storage, sender.clone(), id, generation, reply);
                    }
                    Err(error) => {
                        let _ = reply.send(Err(error));
                    }
                }
                None
            }
            Message::Command(Command::OpenBible {
                id,
                generation: requested,
                reply,
            }) => {
                match admit_open(&storage, loading, id.as_str(), requested, generation) {
                    Ok(storage) => {
                        loading = true;
                        load_bible(storage, sender.clone(), id, generation, reply);
                    }
                    Err(error) => {
                        let _ = reply.send(Err(error));
                    }
                }
                None
            }
            Message::ShowLoaded(loaded) => {
                loading = false;
                let (reply, result) = loaded.current(generation);
                if let Ok(show) = &result {
                    state.open(Arc::clone(show));
                    publish(&events, &mut version, Change::ShowOpened(show.id().clone()));
                }
                let _ = reply.send(result);
                None
            }
            Message::BibleLoaded(loaded) => {
                loading = false;
                let (reply, result) = loaded.current(generation);
                let _ = reply.send(result);
                None
            }
            Message::Command(Command::RequestSnapshot { reply }) => {
                let _ = reply.send(state.snapshot(version));
                None
            }
            Message::Command(Command::StartShow) => state.start().map(Change::ProgramChanged),
            Message::Command(Command::NextSlide) => state.advance(true).map(Change::ProgramChanged),
            Message::Command(Command::PreviousSlide) => {
                state.advance(false).map(Change::ProgramChanged)
            }
        };
        if let Some(change) = change {
            publish(&events, &mut version, change);
        }
    }
}

fn publish(events: &broadcast::Sender<Event>, version: &mut u64, change: Change) {
    *version += 1;
    let _ = events.send(Event {
        version: *version,
        change,
    });
}

fn admit_open(
    storage: &Option<StorageHandle>,
    loading: bool,
    id: &str,
    requested: u64,
    current: u64,
) -> Result<StorageHandle, EngineError> {
    if requested != current {
        return Err(EngineError::stale(id, current));
    }
    if loading {
        return Err(EngineError::Busy);
    }
    storage
        .clone()
        .ok_or_else(|| EngineError::stale(id, current))
}

fn list_library(path: Utf8PathBuf, generation: u64, sender: mpsc::WeakSender<Message>) {
    tokio::spawn(async move {
        let result = tokio::task::spawn_blocking(move || {
            let root =
                ih_store::open_root(&path).map_err(|error| EngineError::read_error(&error))?;
            let catalog = Catalog::from_root(generation, &root);
            Ok((StorageHandle::read_only(root), catalog))
        })
        .await
        .map_err(EngineError::worker_error)
        .and_then(|result| result);
        deliver(sender, Message::Listed(result)).await;
    });
}

fn load_show(
    storage: StorageHandle,
    sender: mpsc::WeakSender<Message>,
    id: ShowId,
    generation: u64,
    reply: Reply<Arc<OpenedShow>>,
) {
    tokio::spawn(async move {
        let key = id.as_str().to_owned();
        let result = storage
            .load_show(id.0.clone(), generation)
            .await
            .map(|loaded| Arc::new(OpenedShow::new(id, loaded)));
        deliver(
            sender,
            Message::ShowLoaded(Loaded {
                id: key,
                generation,
                result,
                reply,
            }),
        )
        .await;
    });
}

fn load_bible(
    storage: StorageHandle,
    sender: mpsc::WeakSender<Message>,
    id: BibleId,
    generation: u64,
    reply: Reply<Arc<OpenedBible>>,
) {
    tokio::spawn(async move {
        let key = id.as_str().to_owned();
        let root = storage.root();
        let result =
            tokio::task::spawn_blocking(move || library::open_bible(&root, id, generation))
                .await
                .map_err(EngineError::worker_error)
                .and_then(|result| result)
                .map(Arc::new);
        deliver(
            sender,
            Message::BibleLoaded(Loaded {
                id: key,
                generation,
                result,
                reply,
            }),
        )
        .await;
    });
}

async fn deliver(sender: mpsc::WeakSender<Message>, message: Message) {
    if let Some(sender) = sender.upgrade() {
        let _ = sender.send(message).await;
    }
}
