//! Actor en memoria. No es el motor de la Etapa 2: solo ejercita el canal.
#![forbid(unsafe_code)]

use std::sync::Arc;
use std::time::Duration;

use arc_swap::ArcSwap;
use ih_model::{Bible, Item, Output, OutputKind, Project, Show, Slide, Stage};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::time::Instant;

use crate::{
    AudioChannel, Bus, BusView, Command, EngineEvents, EngineHandle, Event, Frame, FrameSlots,
    Incoming, Job, Meter, Snapshot, SourceCard, SourceKind,
};

const COMMAND_CAP: usize = 256;
const EVENT_CAP: usize = 64;

struct SlideText {
    lines: Vec<String>,
}

struct SourceDef {
    id: &'static str,
    kind: SourceKind,
    title: &'static str,
    subtitle: String,
    color: u32,
    animated: bool,
    slides: Vec<SlideText>,
}

struct BusState {
    source: Option<usize>,
    index: usize,
}

struct Actor {
    commands: mpsc::Receiver<Command>,
    events: broadcast::Sender<Event>,
    preview_tx: watch::Sender<Picture>,
    program_tx: watch::Sender<Picture>,
    mixer_tx: watch::Sender<Vec<AudioChannel>>,
    sources: Vec<SourceDef>,
    preview: BusState,
    program: BusState,
    audio: Vec<AudioChannel>,
    outputs: Vec<Output>,
    scripture: Slide,
    version: u64,
    fade_at: Option<Instant>,
}

#[derive(Clone, PartialEq)]
struct Picture {
    title: String,
    lines: Vec<String>,
    color: u32,
    animated: bool,
}

impl Picture {
    fn empty() -> Self {
        Self {
            title: "Vacío".into(),
            lines: Vec::new(),
            color: 0x181_b22,
            animated: false,
        }
    }
}

pub fn spawn_mock() -> (EngineHandle, EngineEvents) {
    let (commands_tx, commands_rx) = mpsc::channel(COMMAND_CAP);
    let (events_tx, events_rx) = broadcast::channel(EVENT_CAP);
    let (jobs_tx, jobs_rx) = async_channel::unbounded();
    let (incoming_tx, incoming_rx) = async_channel::bounded(256);
    let (preview_tx, preview_rx) = watch::channel(Picture::empty());
    let (program_tx, program_rx) = watch::channel(Picture::empty());
    let (mixer_tx, mixer_rx) = watch::channel(default_audio());
    let frames = FrameSlots {
        preview: Arc::new(ArcSwap::from_pointee(Frame::empty())),
        program: Arc::new(ArcSwap::from_pointee(Frame::empty())),
    };
    let meters = Arc::new(ArcSwap::from_pointee(Vec::<Meter>::new()));

    // El puente se suscribe antes de que la UI pueda mandar `RequestSnapshot`.
    spawn_thread("ih-core-bridge", move || {
        bridge_loop(events_rx, jobs_rx, incoming_tx);
    });
    let frame_slots = frames.clone();
    let meter_slot = Arc::clone(&meters);
    spawn_thread("ih-core-frames", move || {
        compositor_loop(preview_rx, program_rx, mixer_rx, frame_slots, meter_slot);
    });
    spawn_thread("ih-core-actor", move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("runtime del actor");
        runtime.block_on(async move {
            let mut actor = Actor::new(commands_rx, events_tx, preview_tx, program_tx, mixer_tx);
            actor.run().await;
        });
    });

    let handle = EngineHandle {
        commands: commands_tx,
        jobs: jobs_tx,
        frames,
        meters,
    };
    (
        handle,
        EngineEvents {
            incoming: incoming_rx,
        },
    )
}

fn spawn_thread(name: &str, body: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(body)
        .unwrap_or_else(|_| panic!("no pude crear el hilo {name}"));
}

fn bridge_loop(
    mut events: broadcast::Receiver<Event>,
    jobs: async_channel::Receiver<Job>,
    incoming: async_channel::Sender<Incoming>,
) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime del puente");
    let local = tokio::task::LocalSet::new();
    runtime.block_on(local.run_until(async move {
        loop {
            tokio::select! {
                event = events.recv() => {
                    let message = match event {
                        Ok(event) => Incoming::Event(Box::new(event)),
                        Err(broadcast::error::RecvError::Lagged(skipped)) => Incoming::Lagged(skipped),
                        Err(broadcast::error::RecvError::Closed) => break,
                    };
                    if incoming.send(message).await.is_err() {
                        break;
                    }
                }
                job = jobs.recv() => {
                    let Ok(job) = job else { break };
                    let incoming = incoming.clone();
                    tokio::task::spawn_local(async move {
                        deliver(incoming, job).await;
                    });
                }
            }
        }
    }));
}

async fn deliver(incoming: async_channel::Sender<Incoming>, job: Job) {
    let message = match job {
        Job::Snapshot(reply) => match reply.await {
            Ok(snapshot) => Incoming::Snapshot(Box::new(snapshot)),
            Err(_) => Incoming::ReplyLost { tag: "snapshot" },
        },
        Job::Bus(tag, reply) => match reply.await {
            Ok(result) => Incoming::Bus { tag, result },
            Err(_) => Incoming::ReplyLost { tag },
        },
        Job::Done(tag, reply) => match reply.await {
            Ok(result) => Incoming::Done { tag, result },
            Err(_) => Incoming::ReplyLost { tag },
        },
        Job::Bible(reply) => match reply.await {
            Ok(result) => Incoming::Bible { result },
            Err(_) => Incoming::ReplyLost { tag: "bible" },
        },
    };
    let _ = incoming.send(message).await;
}

fn compositor_loop(
    mut preview_rx: watch::Receiver<Picture>,
    mut program_rx: watch::Receiver<Picture>,
    mixer_rx: watch::Receiver<Vec<AudioChannel>>,
    frames: FrameSlots,
    meters: Arc<ArcSwap<Vec<Meter>>>,
) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime del compositor");
    runtime.block_on(async move {
        let mut preview_gen = 0_u64;
        let mut program_gen = 0_u64;
        let mut phase = 0.0_f32;
        let mut tick = tokio::time::interval(Duration::from_millis(80));
        store_frame(&frames.preview, &preview_rx.borrow(), &mut preview_gen, 0);
        store_frame(&frames.program, &program_rx.borrow(), &mut program_gen, 0);
        loop {
            tokio::select! {
                changed = preview_rx.changed() => {
                    if changed.is_err() { break; }
                    store_frame(&frames.preview, &preview_rx.borrow(), &mut preview_gen, 0);
                }
                changed = program_rx.changed() => {
                    if changed.is_err() { break; }
                    store_frame(&frames.program, &program_rx.borrow(), &mut program_gen, 0);
                }
                _ = tick.tick() => {
                    phase = (phase + 0.45) % std::f32::consts::TAU;
                    if preview_rx.borrow().animated {
                        let tick = preview_gen;
                        store_frame(&frames.preview, &preview_rx.borrow(), &mut preview_gen, tick);
                    }
                    if program_rx.borrow().animated {
                        let tick = program_gen;
                        store_frame(&frames.program, &program_rx.borrow(), &mut program_gen, tick);
                    }
                    publish_meters(&mixer_rx.borrow(), phase, &meters);
                }
            }
        }
    });
}

fn store_frame(slot: &ArcSwap<Frame>, picture: &Picture, generation: &mut u64, tick: u64) {
    *generation = generation.wrapping_add(1);
    let mut lines = picture.lines.clone();
    if picture.animated {
        lines.push(format!("cuadro {tick}"));
    }
    slot.store(Arc::new(Frame {
        generation: *generation,
        title: picture.title.clone(),
        lines,
        color: picture.color,
        animated: picture.animated,
    }));
}

fn publish_meters(channels: &[AudioChannel], phase: f32, slot: &ArcSwap<Vec<Meter>>) {
    let meters = channels
        .iter()
        .enumerate()
        .map(|(index, channel)| {
            let level = if channel.muted {
                0.0
            } else {
                let wave = ((phase + index as f32).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                (channel.gain * (0.3 + 0.7 * wave)).clamp(0.0, 1.0)
            };
            Meter {
                id: channel.id.clone(),
                level,
            }
        })
        .collect();
    slot.store(Arc::new(meters));
}

impl Actor {
    fn new(
        commands: mpsc::Receiver<Command>,
        events: broadcast::Sender<Event>,
        preview_tx: watch::Sender<Picture>,
        program_tx: watch::Sender<Picture>,
        mixer_tx: watch::Sender<Vec<AudioChannel>>,
    ) -> Self {
        Self {
            commands,
            events,
            preview_tx,
            program_tx,
            mixer_tx,
            sources: catalog(),
            preview: BusState {
                source: None,
                index: 0,
            },
            program: BusState {
                source: None,
                index: 0,
            },
            audio: default_audio(),
            outputs: default_outputs(),
            scripture: scripture_slide("Juan 3:16", "Dios amó tanto al mundo que dio a su Hijo."),
            version: 0,
            fade_at: None,
        }
    }

    async fn run(&mut self) {
        loop {
            let fade_at = self.fade_at;
            tokio::select! {
                command = self.commands.recv() => {
                    let Some(command) = command else { break };
                    self.handle(command);
                }
                _ = wait_fade(fade_at) => {
                    self.fade_at = None;
                    self.program = BusState {
                        source: self.preview.source,
                        index: self.preview.index,
                    };
                    self.emit_bus(Bus::Program);
                }
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::RequestSnapshot { reply } => {
                let _ = reply.send(self.snapshot());
            }
            Command::ProjectSelectItem { item_id, reply } => {
                let result = self.select(&item_id);
                let _ = reply.send(result);
            }
            Command::ProjectAdvance { delta, reply } => {
                let result = self.advance(delta);
                let _ = reply.send(result);
            }
            Command::Take { reply } => {
                let result = self.take();
                let _ = reply.send(result);
            }
            Command::Fade { duration_ms, reply } => {
                let result = self.arm_fade(duration_ms);
                let _ = reply.send(result);
            }
            Command::BibleQuery {
                reference, reply, ..
            } => {
                let result = self.bible(&reference);
                let _ = reply.send(result);
            }
            Command::AudioGain { channel_id, gain } => self.set_gain(&channel_id, gain),
            Command::AudioMute { channel_id, muted } => self.set_mute(&channel_id, muted),
        }
    }

    fn select(&mut self, item_id: &str) -> Result<BusView, String> {
        let Some(index) = self.sources.iter().position(|source| source.id == item_id) else {
            return Err(format!("no existe la fuente {item_id}"));
        };
        self.fade_at = None;
        self.preview = BusState {
            source: Some(index),
            index: 0,
        };
        self.emit_bus(Bus::Preview);
        Ok(self.bus_view(Bus::Preview))
    }

    fn advance(&mut self, delta: i32) -> Result<BusView, String> {
        let Some(source_index) = self.preview.source else {
            return Err("no hay nada en preview".into());
        };
        let count = self.sources[source_index].slides.len();
        if count <= 1 {
            return Err("esta fuente no tiene más slides".into());
        }
        let next = self.preview.index as i32 + delta;
        if next < 0 || next >= count as i32 {
            return Err("no hay más slides de ese lado".into());
        }
        self.preview.index = next as usize;
        self.emit_bus(Bus::Preview);
        Ok(self.bus_view(Bus::Preview))
    }

    fn take(&mut self) -> Result<(), String> {
        if self.preview.source.is_none() {
            return Err("no hay nada en preview para pasar al aire".into());
        }
        self.fade_at = None;
        self.program = BusState {
            source: self.preview.source,
            index: self.preview.index,
        };
        self.emit_bus(Bus::Program);
        Ok(())
    }

    fn arm_fade(&mut self, duration_ms: u64) -> Result<(), String> {
        if self.preview.source.is_none() {
            return Err("no hay nada en preview para fundir".into());
        }
        let duration = Duration::from_millis(duration_ms.min(5_000));
        self.fade_at = Some(Instant::now() + duration);
        Ok(())
    }

    fn bible(&mut self, reference: &str) -> Result<Slide, String> {
        let text = match reference {
            "Juan 3:16" => "Dios amó tanto al mundo que dio a su Hijo.",
            "Salmo 23:1" => "El Señor es mi pastor; nada me falta.",
            _ => return Err(format!("el mock no tiene {reference}")),
        };
        self.scripture = scripture_slide(reference, text);
        if let Some(index) = self
            .sources
            .iter()
            .position(|source| source.id == "scripture")
        {
            self.sources[index].subtitle = reference.to_string();
            self.sources[index].slides = vec![SlideText {
                lines: vec![text.into()],
            }];
            if self.preview.source == Some(index) {
                self.emit_bus(Bus::Preview);
            }
        }
        Ok(self.scripture.clone())
    }

    fn set_gain(&mut self, channel_id: &str, gain: f32) {
        let Some(channel) = self
            .audio
            .iter_mut()
            .find(|channel| channel.id == channel_id)
        else {
            return;
        };
        channel.gain = gain.clamp(0.0, 1.0);
        self.emit_audio();
    }

    fn set_mute(&mut self, channel_id: &str, muted: bool) {
        let Some(channel) = self
            .audio
            .iter_mut()
            .find(|channel| channel.id == channel_id)
        else {
            return;
        };
        channel.muted = muted;
        self.emit_audio();
    }

    fn emit_bus(&mut self, bus: Bus) {
        let view = self.bus_view(bus);
        self.publish_pictures();
        self.version += 1;
        let _ = self.events.send(Event::SlideChanged {
            version: self.version,
            bus,
            view,
        });
    }

    fn emit_audio(&mut self) {
        let channels = self.audio.clone();
        let _ = self.mixer_tx.send(channels.clone());
        self.version += 1;
        let _ = self.events.send(Event::AudioChanged {
            version: self.version,
            channels,
        });
    }

    fn publish_pictures(&self) {
        let _ = self.preview_tx.send(self.picture(Bus::Preview));
        let _ = self.program_tx.send(self.picture(Bus::Program));
    }

    fn picture(&self, bus: Bus) -> Picture {
        let state = match bus {
            Bus::Preview => &self.preview,
            Bus::Program => &self.program,
        };
        let Some(index) = state.source else {
            return Picture::empty();
        };
        let source = &self.sources[index];
        let slide = &source.slides[state.index];
        Picture {
            title: source.title.into(),
            lines: slide.lines.clone(),
            color: source.color,
            animated: source.animated,
        }
    }

    fn bus_view(&self, bus: Bus) -> BusView {
        let state = match bus {
            Bus::Preview => &self.preview,
            Bus::Program => &self.program,
        };
        let Some(index) = state.source else {
            return BusView {
                source_id: None,
                title: "Vacío".into(),
                lines: Vec::new(),
                index: 0,
                count: 0,
            };
        };
        let source = &self.sources[index];
        BusView {
            source_id: Some(source.id.into()),
            title: source.title.into(),
            lines: source.slides[state.index].lines.clone(),
            index: state.index,
            count: source.slides.len(),
        }
    }

    fn snapshot(&self) -> Snapshot {
        let show = Show {
            id: "song".into(),
            name: "Canto de gracia".into(),
            slides: song_slides(),
        };
        Snapshot {
            version: self.version,
            project: Project {
                id: "culto".into(),
                name: "Culto del domingo".into(),
                show_ids: vec!["song".into()],
            },
            show,
            bible: Bible {
                id: "demo".into(),
                name: "Demo".into(),
                abbreviation: "DM".into(),
            },
            scripture: self.scripture.clone(),
            sources: self
                .sources
                .iter()
                .map(|source| SourceCard {
                    id: source.id.into(),
                    kind: source.kind,
                    title: source.title.into(),
                    subtitle: source.subtitle.clone(),
                })
                .collect(),
            preview: self.bus_view(Bus::Preview),
            program: self.bus_view(Bus::Program),
            audio: self.audio.clone(),
            outputs: self.outputs.clone(),
            stage: Stage {
                id: "stage-main".into(),
                name: "Escenario".into(),
                output_id: Some("stage".into()),
            },
        }
    }
}

async fn wait_fade(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

fn scripture_slide(reference: &str, text: &str) -> Slide {
    Slide {
        id: reference.into(),
        group: Some(reference.into()),
        items: vec![Item {
            id: "verse".into(),
            text: text.into(),
        }],
    }
}

fn song_slides() -> Vec<Slide> {
    [
        "tu gracia nos alcanza",
        "cantamos en tu casa",
        "el domingo es para vos",
    ]
    .into_iter()
    .enumerate()
    .map(|(index, line)| Slide {
        id: format!("song-{index}"),
        group: Some(if index == 1 { "coro" } else { "estrofa" }.into()),
        items: vec![Item {
            id: format!("line-{index}"),
            text: line.into(),
        }],
    })
    .collect()
}

fn catalog() -> Vec<SourceDef> {
    vec![
        SourceDef {
            id: "song",
            kind: SourceKind::Song,
            title: "Canto de gracia",
            subtitle: "3 slides".into(),
            color: 0x243_044,
            animated: false,
            slides: song_slides()
                .into_iter()
                .map(|slide| SlideText {
                    lines: slide.items.into_iter().map(|item| item.text).collect(),
                })
                .collect(),
        },
        SourceDef {
            id: "scripture",
            kind: SourceKind::Scripture,
            title: "Juan 3:16",
            subtitle: "versículo".into(),
            color: 0x2a_2e24,
            animated: false,
            slides: vec![SlideText {
                lines: vec!["Dios amó tanto al mundo que dio a su Hijo.".into()],
            }],
        },
        SourceDef {
            id: "image",
            kind: SourceKind::Image,
            title: "Foto del templo",
            subtitle: "imagen".into(),
            color: 0x3a_2e22,
            animated: false,
            slides: vec![SlideText {
                lines: vec!["imagen fija".into()],
            }],
        },
        SourceDef {
            id: "video",
            kind: SourceKind::Video,
            title: "Anuncio",
            subtitle: "video".into(),
            color: 0x2a_2030,
            animated: true,
            slides: vec![SlideText {
                lines: vec!["reproduciendo".into()],
            }],
        },
        SourceDef {
            id: "black",
            kind: SourceKind::Black,
            title: "Pantalla en negro",
            subtitle: "corte a negro".into(),
            color: 0x050_505,
            animated: false,
            slides: vec![SlideText { lines: Vec::new() }],
        },
        SourceDef {
            id: "logo",
            kind: SourceKind::Logo,
            title: "Logo",
            subtitle: "marca".into(),
            color: 0x1e_2430,
            animated: false,
            slides: vec![SlideText {
                lines: vec!["IGLESIA".into()],
            }],
        },
    ]
}

fn default_audio() -> Vec<AudioChannel> {
    vec![
        AudioChannel {
            id: "master".into(),
            name: "Master".into(),
            gain: 0.8,
            muted: false,
        },
        AudioChannel {
            id: "music".into(),
            name: "Música".into(),
            gain: 0.7,
            muted: false,
        },
        AudioChannel {
            id: "mic".into(),
            name: "Micrófono".into(),
            gain: 0.75,
            muted: false,
        },
        AudioChannel {
            id: "track".into(),
            name: "Pista".into(),
            gain: 0.55,
            muted: true,
        },
    ]
}

fn default_outputs() -> Vec<Output> {
    vec![
        Output {
            id: "audience".into(),
            name: "Pantalla principal".into(),
            connected: true,
            displaced: false,
            kind: OutputKind::Audience,
        },
        Output {
            id: "stage".into(),
            name: "Escenario".into(),
            connected: false,
            displaced: true,
            kind: OutputKind::Stage,
        },
    ]
}
