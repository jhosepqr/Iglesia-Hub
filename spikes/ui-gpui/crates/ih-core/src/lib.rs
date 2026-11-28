//! API que la UI consume. El actor de este crate es un mock en memoria.
#![forbid(unsafe_code)]

mod gate;
mod mock;
mod policy;

pub use gate::{Gate, VersionGate};
pub use mock::spawn_mock;
pub use policy::{CommandClass, QueueNotice, queue_notice};

use std::sync::Arc;

use arc_swap::ArcSwap;
use async_channel::Receiver;
use ih_model::{Bible, Output, Project, Show, Slide, Stage};
use thiserror::Error;
use tokio::sync::{mpsc, oneshot};

/// Falla al encolar un comando sin bloquear el hilo de la UI.
#[derive(Debug, Error)]
pub enum SendFail {
    /// La cola del actor está llena. El comando no se encoló.
    #[error("motor ocupado")]
    Busy,
    /// El actor ya no escucha.
    #[error("motor cerrado")]
    Closed,
}

/// Hecho chico del documento. Cada valor incrementa la versión en uno.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    SlideChanged {
        version: u64,
        bus: Bus,
        view: BusView,
    },
    AudioChanged {
        version: u64,
        channels: Vec<AudioChannel>,
    },
    OutputDisplaced {
        version: u64,
        id: String,
        displaced: bool,
    },
}

impl Event {
    pub fn version(&self) -> u64 {
        match self {
            Event::SlideChanged { version, .. }
            | Event::AudioChanged { version, .. }
            | Event::OutputDisplaced { version, .. } => *version,
        }
    }
}

/// Bus del operador. Preview no está en el aire; programa sí.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    Preview,
    Program,
}

/// Lo que la UI puede rotular sin leer píxeles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BusView {
    pub source_id: Option<String>,
    pub title: String,
    pub lines: Vec<String>,
    pub index: usize,
    pub count: usize,
}

/// Tarjeta de la grilla.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceCard {
    pub id: String,
    pub kind: SourceKind,
    pub title: String,
    pub subtitle: String,
}

/// Tipo de tarjeta del layout nuevo. No es el `ShowType` completo de FreeShow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Song,
    Scripture,
    Image,
    Video,
    Black,
    Logo,
}

/// Canal de la consola. El nivel en vivo no viaja acá.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioChannel {
    pub id: String,
    pub name: String,
    pub gain: f32,
    pub muted: bool,
}

/// Estado completo para resincronizar. No lleva píxeles ni `Sender`.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub version: u64,
    pub project: Project,
    pub show: Show,
    pub bible: Bible,
    pub scripture: Slide,
    pub sources: Vec<SourceCard>,
    pub preview: BusView,
    pub program: BusView,
    pub audio: Vec<AudioChannel>,
    pub outputs: Vec<Output>,
    pub stage: Stage,
}

/// Comando de la UI hacia el actor.
///
/// Las respuestas puntuales viajan en el `oneshot` del propio comando.
/// El `broadcast` no las repite.
pub enum Command {
    RequestSnapshot {
        reply: oneshot::Sender<Snapshot>,
    },
    ProjectSelectItem {
        item_id: String,
        reply: oneshot::Sender<Result<BusView, String>>,
    },
    ProjectAdvance {
        delta: i32,
        reply: oneshot::Sender<Result<BusView, String>>,
    },
    Take {
        reply: oneshot::Sender<Result<(), String>>,
    },
    Fade {
        duration_ms: u64,
        reply: oneshot::Sender<Result<(), String>>,
    },
    BibleQuery {
        bible_id: String,
        reference: String,
        reply: oneshot::Sender<Result<Slide, String>>,
    },
    AudioGain {
        channel_id: String,
        gain: f32,
    },
    AudioMute {
        channel_id: String,
        muted: bool,
    },
}

/// Lo que el hilo puente entrega al loop de GPUI, ya fuera de tokio.
#[derive(Debug)]
pub enum Incoming {
    Event(Box<Event>),
    Lagged(u64),
    Snapshot(Box<Snapshot>),
    Bus {
        tag: &'static str,
        result: Result<BusView, String>,
    },
    Done {
        tag: &'static str,
        result: Result<(), String>,
    },
    Bible {
        result: Result<Slide, String>,
    },
    ReplyLost {
        tag: &'static str,
    },
}

/// Último frame de un bus. Lo pisa el compositor; no entra al actor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub generation: u64,
    pub title: String,
    pub lines: Vec<String>,
    pub color: u32,
    pub animated: bool,
}

impl Frame {
    pub fn empty() -> Self {
        Self {
            generation: 0,
            title: "Vacío".into(),
            lines: Vec::new(),
            color: 0x181_b22,
            animated: false,
        }
    }
}

/// Slots de preview y programa. `ArcSwap` pisa el frame anterior.
#[derive(Clone)]
pub struct FrameSlots {
    pub preview: Arc<ArcSwap<Frame>>,
    pub program: Arc<ArcSwap<Frame>>,
}

/// Niveles de medidor. Tampoco son eventos versionados.
#[derive(Clone, Debug, PartialEq)]
pub struct Meter {
    pub id: String,
    pub level: f32,
}

/// Último nivel de cada canal. El compositor lo pisa; la UI lo lee en el cuadro.
pub type MeterSlot = Arc<ArcSwap<Vec<Meter>>>;

/// Handle para `try_send` y para enganchar respuestas.
#[derive(Clone)]
pub struct EngineHandle {
    commands: mpsc::Sender<Command>,
    jobs: async_channel::Sender<Job>,
    frames: FrameSlots,
    meters: Arc<ArcSwap<Vec<Meter>>>,
}

/// Receptor de hechos y respuestas, creado antes del primer snapshot.
pub struct EngineEvents {
    pub incoming: Receiver<Incoming>,
}

pub(crate) enum Job {
    Snapshot(oneshot::Receiver<Snapshot>),
    Bus(&'static str, oneshot::Receiver<Result<BusView, String>>),
    Done(&'static str, oneshot::Receiver<Result<(), String>>),
    Bible(oneshot::Receiver<Result<Slide, String>>),
}

impl EngineHandle {
    pub fn frames(&self) -> &FrameSlots {
        &self.frames
    }

    pub fn meters(&self) -> MeterSlot {
        Arc::clone(&self.meters)
    }

    /// Encola sin esperar. `Busy` significa que el comando se descartó.
    pub fn try_send(&self, command: Command) -> Result<(), SendFail> {
        match self.commands.try_send(command) {
            Ok(()) => Ok(()),
            Err(mpsc::error::TrySendError::Full(_)) => Err(SendFail::Busy),
            Err(mpsc::error::TrySendError::Closed(_)) => Err(SendFail::Closed),
        }
    }

    pub fn request_snapshot(&self) -> Result<(), SendFail> {
        let (tx, rx) = oneshot::channel();
        self.try_send(Command::RequestSnapshot { reply: tx })?;
        self.enqueue(Job::Snapshot(rx))
    }

    pub fn select_item(&self, item_id: String) -> Result<(), SendFail> {
        let (tx, rx) = oneshot::channel();
        self.try_send(Command::ProjectSelectItem { item_id, reply: tx })?;
        self.enqueue(Job::Bus("preview", rx))
    }

    pub fn advance(&self, delta: i32) -> Result<(), SendFail> {
        let (tx, rx) = oneshot::channel();
        self.try_send(Command::ProjectAdvance { delta, reply: tx })?;
        self.enqueue(Job::Bus("slide", rx))
    }

    pub fn take(&self) -> Result<(), SendFail> {
        let (tx, rx) = oneshot::channel();
        self.try_send(Command::Take { reply: tx })?;
        self.enqueue(Job::Done("take", rx))
    }

    pub fn fade(&self, duration_ms: u64) -> Result<(), SendFail> {
        let (tx, rx) = oneshot::channel();
        self.try_send(Command::Fade {
            duration_ms,
            reply: tx,
        })?;
        self.enqueue(Job::Done("fade", rx))
    }

    pub fn bible_query(&self, bible_id: String, reference: String) -> Result<(), SendFail> {
        let (tx, rx) = oneshot::channel();
        self.try_send(Command::BibleQuery {
            bible_id,
            reference,
            reply: tx,
        })?;
        self.enqueue(Job::Bible(rx))
    }

    pub fn gain(&self, channel_id: String, gain: f32) -> Result<(), SendFail> {
        self.try_send(Command::AudioGain { channel_id, gain })
    }

    pub fn mute(&self, channel_id: String, muted: bool) -> Result<(), SendFail> {
        self.try_send(Command::AudioMute { channel_id, muted })
    }

    fn enqueue(&self, job: Job) -> Result<(), SendFail> {
        self.jobs.try_send(job).map_err(|err| match err {
            async_channel::TrySendError::Full(_) => SendFail::Busy,
            async_channel::TrySendError::Closed(_) => SendFail::Closed,
        })
    }
}

/// Corre el mock: suscribe el puente, después la UI puede pedir el snapshot.
pub fn self_test() -> Result<(), String> {
    let (engine, mut events) = spawn_mock();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .map_err(|err| err.to_string())?;
    runtime.block_on(async {
        engine.request_snapshot().map_err(|err| err.to_string())?;
        let snap = wait_snapshot(&mut events).await?;
        if snap.version != 0 {
            return Err(format!("versión inicial {}", snap.version));
        }
        if snap.sources.len() < 6 {
            return Err("faltan tarjetas".into());
        }
        engine
            .select_item("song".into())
            .map_err(|err| err.to_string())?;
        let event = wait_event(&mut events).await?;
        if event.version() != 1 {
            return Err(format!("se esperaba versión 1, llegó {}", event.version()));
        }
        wait_preview_title(&engine, "Canto de gracia").await?;
        engine.take().map_err(|err| err.to_string())?;
        let taken = wait_event(&mut events).await?;
        if taken.version() != 2 {
            return Err(format!(
                "el corte no avanzó la versión: {}",
                taken.version()
            ));
        }
        engine.advance(1).map_err(|err| err.to_string())?;
        let next = wait_event(&mut events).await?;
        if next.version() != 3 {
            return Err(format!("el slide no fue contiguo: {}", next.version()));
        }
        engine
            .bible_query("demo".into(), "Juan 3:16".into())
            .map_err(|err| err.to_string())?;
        match wait_bible(&mut events).await? {
            Ok(slide) => {
                if slide.items.is_empty() {
                    return Err("la consulta bíblica volvió vacía".into());
                }
            }
            Err(reason) => return Err(reason),
        }
        let mut gate = VersionGate::default();
        gate.on_snapshot(2);
        if !matches!(gate.on_event(2), Gate::Ignore) {
            return Err("un evento viejo no se ignoró".into());
        }
        if !matches!(gate.on_event(4), Gate::Gap) {
            return Err("un hueco de versión no se detectó".into());
        }
        let caught_up =
            gate::versions_after_snapshot(5, &[6, 4, 7, 6]).map_err(|_| "había un hueco")?;
        if caught_up != [6, 7] {
            return Err(format!("el snapshot no reordenó los hechos: {caught_up:?}"));
        }
        Ok(())
    })
}

#[test]
fn mock_actor_matches_the_channel_contract() {
    self_test().unwrap_or_else(|error| panic!("{error}"));
}

async fn wait_preview_title(engine: &EngineHandle, title: &str) -> Result<(), String> {
    for _ in 0..50 {
        if engine.frames().preview.load().title == title {
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    Err(format!(
        "el frame de preview quedó en «{}»",
        engine.frames().preview.load().title
    ))
}

async fn wait_snapshot(events: &mut EngineEvents) -> Result<Snapshot, String> {
    loop {
        match recv(events).await? {
            Incoming::Snapshot(snapshot) => return Ok(*snapshot),
            Incoming::Lagged(_) | Incoming::Event(_) => {}
            other => {
                return Err(format!(
                    "inesperado mientras llegaba el snapshot: {other:?}"
                ));
            }
        }
    }
}

async fn wait_event(events: &mut EngineEvents) -> Result<Event, String> {
    loop {
        match recv(events).await? {
            Incoming::Event(event) => return Ok(*event),
            Incoming::Done { result: Ok(()), .. } | Incoming::Bus { result: Ok(_), .. } => {}
            Incoming::Done {
                result: Err(reason),
                ..
            }
            | Incoming::Bus {
                result: Err(reason),
                ..
            } => {
                return Err(reason);
            }
            Incoming::Lagged(skipped) => {
                return Err(format!("lag inesperado de {skipped}"));
            }
            Incoming::Snapshot(_) | Incoming::Bible { .. } | Incoming::ReplyLost { .. } => {}
        }
    }
}

async fn wait_bible(events: &mut EngineEvents) -> Result<Result<Slide, String>, String> {
    loop {
        match recv(events).await? {
            Incoming::Bible { result } => return Ok(result),
            Incoming::Event(_) | Incoming::Done { .. } | Incoming::Bus { .. } => {}
            other => return Err(format!("inesperado en la consulta: {other:?}")),
        }
    }
}

async fn recv(events: &mut EngineEvents) -> Result<Incoming, String> {
    tokio::time::timeout(std::time::Duration::from_secs(2), events.incoming.recv())
        .await
        .map_err(|_| "timeout esperando al mock".to_string())?
        .map_err(|_| "el puente de eventos se cerró".to_string())
}
