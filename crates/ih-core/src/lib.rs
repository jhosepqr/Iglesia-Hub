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

mod playback;
mod storage;

pub use playback::{OpenedShow, ProgramSlide, SlideSummary};
pub use storage::{StorageCommand, StorageError, StorageHandle, StorageReceipt, StorageReply};

use ih_store::{DataRoot, ShowId, StoreError};
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, oneshot};

const QUEUE_CAPACITY: usize = 256;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("el motor está ocupado")]
    Busy,
    #[error("el motor está cerrado")]
    Closed,
    #[error("la tarea de lectura terminó inesperadamente")]
    LoadWorker(#[source] tokio::task::JoinError),
    #[error(transparent)]
    Store(#[from] Box<StoreError>),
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
    OpenShow {
        id: ShowId,
        reply: oneshot::Sender<Result<Arc<OpenedShow>, EngineError>>,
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
    ShowOpened(ShowId),
    ProgramChanged(ProgramSlide),
}

#[derive(Clone)]
pub struct EngineHandle {
    commands: mpsc::Sender<Message>,
    events: broadcast::Sender<Event>,
    storage: StorageHandle,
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

    /// Acceso a la cola del motor para edición, guardado, renombrado y backup.
    pub fn storage(&self) -> &StorageHandle {
        &self.storage
    }

    /// Suscribirse antes de pedir el primer snapshot. Si se pierde un evento,
    /// pedir otro snapshot para recuperar el estado actual.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }
}

/// Arranca el actor en el runtime de Tokio activo. El disco se lee en un worker.
pub fn spawn(root: DataRoot) -> EngineHandle {
    spawn_with_storage(StorageHandle::spawn(root))
}

fn spawn_with_storage(storage: StorageHandle) -> EngineHandle {
    let (commands, receiver) = mpsc::channel(QUEUE_CAPACITY);
    let (events, _) = broadcast::channel(QUEUE_CAPACITY);
    tokio::spawn(run(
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

type OpenReply = oneshot::Sender<Result<Arc<OpenedShow>, EngineError>>;

enum Message {
    Command(Command),
    Loaded {
        loaded: Result<Arc<OpenedShow>, EngineError>,
        reply: OpenReply,
    },
}

async fn run(
    storage: StorageHandle,
    mut receiver: mpsc::Receiver<Message>,
    sender: mpsc::WeakSender<Message>,
    events: broadcast::Sender<Event>,
) {
    let mut state = playback::Playback::default();
    let mut loading = false;
    let mut version = 0;
    while let Some(message) = receiver.recv().await {
        let change = match message {
            Message::Command(Command::OpenShow { id, reply }) => {
                if loading {
                    let _ = reply.send(Err(EngineError::Busy));
                } else {
                    loading = true;
                    load_show(storage.clone(), sender.clone(), id, reply);
                }
                None
            }
            Message::Loaded { loaded, reply } => {
                loading = false;
                match loaded {
                    Ok(show) => {
                        let change = Change::ShowOpened(show.id().clone());
                        state.open(Arc::clone(&show));
                        version += 1;
                        let _ = events.send(Event { version, change });
                        let _ = reply.send(Ok(show));
                    }
                    Err(error) => {
                        let _ = reply.send(Err(error));
                    }
                }
                None
            }
            Message::Command(Command::RequestSnapshot { reply }) => {
                let _ = reply.send(state.snapshot(version));
                None
            }
            Message::Command(Command::StartShow) => state.start(),
            Message::Command(Command::NextSlide) => state.advance(true),
            Message::Command(Command::PreviousSlide) => state.advance(false),
        };

        if let Some(program) = change {
            version += 1;
            let _ = events.send(Event {
                version,
                change: Change::ProgramChanged(program),
            });
        }
    }
}

fn load_show(
    storage: StorageHandle,
    sender: mpsc::WeakSender<Message>,
    id: ShowId,
    reply: OpenReply,
) {
    tokio::spawn(async move {
        let loaded = storage
            .load_show(id.clone())
            .await
            .map(|loaded| Arc::new(OpenedShow::new(id, loaded)));
        if let Some(sender) = sender.upgrade() {
            let _ = sender.send(Message::Loaded { loaded, reply }).await;
        }
    });
}
