//! Actor del motor. Abre proyectos preparados fuera del loop de comandos.

mod editor;
pub use editor::{ShowEditor, TextAddress, TextEditError};
pub use ih_store::ShowId;
mod project;

pub use project::{Cue, PreparedProject, ProjectError, SlideCue};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

const COMMAND_CAPACITY: usize = 32;
const EVENT_CAPACITY: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    pub version: u64,
    pub project_id: Option<String>,
    pub cue: Option<Cue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    ProjectOpened { version: u64, id: String },
    ItemSelected { version: u64, index: usize },
}

#[derive(Debug, Clone, Copy)]
pub enum Direction {
    Next,
    Previous,
}

pub enum Command {
    RequestSnapshot {
        reply: oneshot::Sender<Snapshot>,
    },
    OpenProject(PreparedProject),
    SelectItem {
        index: usize,
        reply: oneshot::Sender<Result<(), EngineError>>,
    },
    Advance(Direction),
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    #[error("la cola de comandos del motor está llena")]
    Busy,
    #[error("el motor está cerrado")]
    Closed,
    #[error("no existe el ítem {0} en el proyecto activo")]
    ItemNotFound(usize),
}

#[derive(Clone)]
pub struct EngineHandle {
    commands: mpsc::Sender<Command>,
    events: broadcast::Sender<Event>,
    live: watch::Receiver<Option<Cue>>,
}

impl EngineHandle {
    /// Inicia el actor en el runtime Tokio actual.
    pub fn spawn() -> Self {
        let (commands, inbox) = mpsc::channel(COMMAND_CAPACITY);
        let (events, _) = broadcast::channel(EVENT_CAPACITY);
        let (on_air, live) = watch::channel(None);
        tokio::spawn(run(inbox, events.clone(), on_air));
        Self {
            commands,
            events,
            live,
        }
    }

    /// Suscribirse antes de pedir el snapshot. Ante `Lagged`, el cliente pide
    /// un snapshot nuevo y descarta los eventos con versión igual o anterior.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    pub fn live(&self) -> watch::Receiver<Option<Cue>> {
        self.live.clone()
    }

    /// Encola sin bloquear al cliente.
    pub fn try_send(&self, command: Command) -> Result<(), EngineError> {
        self.commands.try_send(command).map_err(|err| match err {
            mpsc::error::TrySendError::Full(_) => EngineError::Busy,
            mpsc::error::TrySendError::Closed(_) => EngineError::Closed,
        })
    }
}

async fn run(
    mut inbox: mpsc::Receiver<Command>,
    events: broadcast::Sender<Event>,
    live: watch::Sender<Option<Cue>>,
) {
    let mut project: Option<PreparedProject> = None;
    let mut cursor = 0;
    let mut version = 0;

    while let Some(command) = inbox.recv().await {
        let current = project.as_ref().and_then(|p| p.cues.get(cursor));
        let previous_item = current.map(|cue| cue.item_index);
        let (next_cursor, acknowledgement) = match command {
            Command::RequestSnapshot { reply } => {
                let _ = reply.send(Snapshot {
                    version,
                    project_id: project.as_ref().map(|p| p.id.clone()),
                    cue: current.cloned(),
                });
                continue;
            }
            Command::OpenProject(prepared) => {
                version += 1;
                let id = prepared.id.clone();
                live.send_replace(prepared.cues.first().cloned());
                project = Some(prepared);
                cursor = 0;
                let _ = events.send(Event::ProjectOpened { version, id });
                continue;
            }
            Command::SelectItem { index, reply } => {
                let next = project
                    .as_ref()
                    .and_then(|p| p.cues.iter().position(|cue| cue.item_index == index));
                let Some(next) = next else {
                    let _ = reply.send(Err(EngineError::ItemNotFound(index)));
                    continue;
                };
                (Some(next), Some(reply))
            }
            Command::Advance(Direction::Next) => (cursor.checked_add(1), None),
            Command::Advance(Direction::Previous) => (cursor.checked_sub(1), None),
        };
        if let Some((next, cue)) = next_cursor
            .filter(|&next| next != cursor)
            .and_then(|next| Some((next, project.as_ref()?.cues.get(next)?)))
        {
            cursor = next;
            live.send_replace(Some(cue.clone()));
            if previous_item != Some(cue.item_index) {
                version += 1;
                let _ = events.send(Event::ItemSelected {
                    version,
                    index: cue.item_index,
                });
            }
        }
        if let Some(reply) = acknowledgement {
            let _ = reply.send(Ok(()));
        }
    }
}
