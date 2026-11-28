//! Layout de la consola y la política de cola llena.
#![forbid(unsafe_code)]

use std::collections::HashMap;

use gpui::{
    App, Application, Bounds, Context, MouseButton, SharedString, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, rgb, size,
};
use ih_core::{
    AudioChannel, Bus, BusView, CommandClass, EngineHandle, Event, Frame, FrameSlots, Gate,
    Incoming, Meter, MeterSlot, QueueNotice, SendFail, Snapshot, SourceCard, SourceKind,
    VersionGate, queue_notice, spawn_mock,
};
use ih_model::{Output, OutputKind};

const CANVAS: u32 = 0x12141a;
const PANEL: u32 = 0x1c1f27;
const CARD: u32 = 0x262a33;
const TEXT: u32 = 0xf2f3f5;
const MUTED: u32 = 0xa8aeb8;
const PREVIEW: u32 = 0xd4a24c;
const PROGRAM: u32 = 0xc4453c;
const LINE: u32 = 0x3a3f4a;
#[cfg(windows)]
const RENDERER: &str = "D3D11";
#[cfg(not(windows))]
const RENDERER: &str = "Vulkan (blade)";

const BUSY: &str = "Motor ocupado. No se aplicó. Tocá de nuevo.";
const SYNC: &str = "sincronizando";
const RECONNECT: &str = "Reconectando…";
const LOADING: &str = "Cargando…";

struct Pending<T> {
    value: T,
    queued: bool,
}

pub struct Console {
    engine: EngineHandle,
    gate: VersionGate,
    buffered: Vec<Event>,
    snapshot_inflight: bool,
    snapshot_again: bool,
    snapshot_retry: bool,
    started: bool,
    dead: bool,
    banner: Option<String>,
    project_name: String,
    sources: Vec<SourceCard>,
    preview: BusView,
    program: BusView,
    audio: Vec<AudioChannel>,
    outputs: Vec<Output>,
    stage_name: String,
    pending_gains: HashMap<String, Pending<f32>>,
    pending_mutes: HashMap<String, Pending<bool>>,
    frames: FrameSlots,
    meters: MeterSlot,
}

pub fn run() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(SharedString::from(format!(
                        "Iglesia Hub — GPUI · {RENDERER}"
                    ))),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(Console::new),
        )
        .expect("abrir la ventana de la consola");
        cx.activate(true);
    });
}

impl Console {
    fn new(cx: &mut Context<Self>) -> Self {
        let (engine, events) = spawn_mock();
        let frames = engine.frames().clone();
        let meters = engine.meters();
        let incoming = events.incoming;
        cx.spawn(async move |this, cx| {
            loop {
                let message = match incoming.recv().await {
                    Ok(message) => message,
                    Err(_) => break,
                };
                if this
                    .update(cx, |console, cx| {
                        console.ingest(message);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            engine,
            gate: VersionGate::default(),
            buffered: Vec::new(),
            snapshot_inflight: false,
            snapshot_again: false,
            snapshot_retry: false,
            started: false,
            dead: false,
            banner: None,
            project_name: String::new(),
            sources: Vec::new(),
            preview: empty_view(),
            program: empty_view(),
            audio: Vec::new(),
            outputs: Vec::new(),
            stage_name: String::new(),
            pending_gains: HashMap::new(),
            pending_mutes: HashMap::new(),
            frames,
            meters,
        }
    }

    fn ingest(&mut self, message: Incoming) {
        match message {
            Incoming::Event(event) => self.on_event(*event),
            Incoming::Lagged(_) => {
                self.gate.on_lag();
                self.buffered.clear();
                self.banner = Some(RECONNECT.into());
                self.ensure_snapshot();
            }
            Incoming::Snapshot(snapshot) => self.on_snapshot(*snapshot),
            Incoming::Bus { result: Ok(_), .. } | Incoming::Done { result: Ok(()), .. } => {}
            Incoming::Bus {
                result: Err(reason),
                ..
            }
            | Incoming::Done {
                result: Err(reason),
                ..
            } => {
                self.banner = Some(reason);
            }
            Incoming::Bible { result: Ok(slide) } => {
                let reference = slide.group.unwrap_or_else(|| "versículo".into());
                let text = slide
                    .items
                    .first()
                    .map(|item| item.text.as_str())
                    .unwrap_or("");
                self.banner = Some(format!("{reference} — {text}"));
            }
            Incoming::Bible {
                result: Err(reason),
            } => self.banner = Some(reason),
            Incoming::ReplyLost { tag } => {
                if tag == "snapshot" {
                    self.snapshot_inflight = false;
                }
                self.banner = Some(format!("Se perdió la respuesta de {tag}"));
                if tag == "snapshot" {
                    self.ensure_snapshot();
                }
            }
        }
    }

    fn on_event(&mut self, event: Event) {
        if !self.gate.is_live() {
            self.buffered.push(event);
            return;
        }
        match self.gate.on_event(event.version()) {
            Gate::Apply => self.apply(event),
            Gate::Ignore => {}
            Gate::Gap => {
                self.buffered.clear();
                self.banner = Some(RECONNECT.into());
                self.ensure_snapshot();
            }
        }
    }

    fn on_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot_inflight = false;
        let version = snapshot.version;
        self.install(snapshot);
        self.gate.on_snapshot(version);
        let buffered = std::mem::take(&mut self.buffered);
        let mut events: Vec<Event> = buffered
            .into_iter()
            .filter(|event| event.version() > version)
            .collect();
        events.sort_by_key(Event::version);
        events.dedup_by_key(|event| event.version());
        let mut gap = false;
        for event in events {
            match self.gate.on_event(event.version()) {
                Gate::Apply => self.apply(event),
                Gate::Ignore => {}
                Gate::Gap => {
                    gap = true;
                    break;
                }
            }
        }
        if gap || self.snapshot_again {
            self.snapshot_again = false;
            self.ensure_snapshot();
            return;
        }
        self.clear_sync_banner();
    }

    fn install(&mut self, snapshot: Snapshot) {
        self.project_name = snapshot.project.name;
        self.sources = snapshot.sources;
        self.preview = snapshot.preview;
        self.program = snapshot.program;
        self.outputs = snapshot.outputs;
        self.stage_name = snapshot.stage.name;
        self.audio = snapshot.audio;
        self.pending_gains.retain(|id, pending| {
            self.audio
                .iter()
                .find(|channel| channel.id == *id)
                .is_none_or(|channel| (channel.gain - pending.value).abs() > 0.01)
        });
        self.pending_mutes.retain(|id, pending| {
            self.audio
                .iter()
                .find(|channel| channel.id == *id)
                .is_none_or(|channel| channel.muted != pending.value)
        });
    }

    fn apply(&mut self, event: Event) {
        match event {
            Event::SlideChanged { bus, view, .. } => match bus {
                Bus::Preview => self.preview = view,
                Bus::Program => self.program = view,
            },
            Event::AudioChanged { channels, .. } => {
                self.pending_gains.retain(|id, pending| {
                    channels
                        .iter()
                        .find(|channel| channel.id == *id)
                        .is_none_or(|channel| (pending.value - channel.gain).abs() > 0.01)
                });
                self.pending_mutes.retain(|id, pending| {
                    channels
                        .iter()
                        .find(|channel| channel.id == *id)
                        .is_none_or(|channel| pending.value != channel.muted)
                });
                self.audio = channels;
                if self.pending_gains.is_empty()
                    && self.pending_mutes.is_empty()
                    && self.banner.as_deref() == Some(SYNC)
                {
                    self.banner = None;
                }
            }
            Event::OutputDisplaced { id, displaced, .. } => {
                if let Some(output) = self.outputs.iter_mut().find(|output| output.id == id) {
                    output.displaced = displaced;
                    output.connected = !displaced;
                }
            }
        }
    }

    fn ensure_snapshot(&mut self) {
        if self.dead {
            return;
        }
        if self.snapshot_inflight {
            self.snapshot_again = true;
            return;
        }
        self.gate.on_lag();
        let result = self.engine.request_snapshot();
        if result.is_ok() {
            self.snapshot_inflight = true;
            self.snapshot_retry = false;
            if self.banner.is_none() {
                self.banner = Some(LOADING.into());
            }
            return;
        }
        self.note(&result, CommandClass::Resync);
    }

    fn pump(&mut self) {
        if !self.started {
            self.started = true;
            self.ensure_snapshot();
        }
        if self.snapshot_retry && !self.snapshot_inflight && !self.dead {
            self.snapshot_retry = false;
            self.ensure_snapshot();
        }
        self.flush_gain();
        self.flush_mute();
    }

    fn flush_gain(&mut self) {
        let Some((id, value)) = self
            .pending_gains
            .iter()
            .find(|(_, pending)| !pending.queued)
            .map(|(id, pending)| (id.clone(), pending.value))
        else {
            return;
        };
        if self.dead {
            return;
        }
        let result = self.engine.gain(id.clone(), value);
        if result.is_ok() {
            if let Some(pending) = self.pending_gains.get_mut(&id)
                && (pending.value - value).abs() <= 0.01
            {
                pending.queued = true;
            }
            return;
        }
        self.note(&result, CommandClass::Coalesced);
    }

    fn flush_mute(&mut self) {
        let Some((id, value)) = self
            .pending_mutes
            .iter()
            .find(|(_, pending)| !pending.queued)
            .map(|(id, pending)| (id.clone(), pending.value))
        else {
            return;
        };
        if self.dead {
            return;
        }
        let result = self.engine.mute(id.clone(), value);
        if result.is_ok() {
            if let Some(pending) = self.pending_mutes.get_mut(&id)
                && pending.value == value
            {
                pending.queued = true;
            }
            return;
        }
        self.note(&result, CommandClass::Coalesced);
    }

    fn send_discrete(&mut self, send: impl FnOnce(&EngineHandle) -> Result<(), SendFail>) {
        if self.dead {
            return;
        }
        let result = send(&self.engine);
        self.note(&result, CommandClass::Discrete);
    }

    fn note(&mut self, result: &Result<(), SendFail>, class: CommandClass) {
        match queue_notice(result, class) {
            QueueNotice::Queued => {
                if matches!(self.banner.as_deref(), Some(BUSY) | Some(SYNC)) {
                    self.banner = None;
                }
            }
            QueueNotice::Busy(text) => {
                if class == CommandClass::Resync {
                    self.snapshot_retry = true;
                }
                self.banner = Some(text.into());
            }
            QueueNotice::Closed(text) => {
                self.dead = true;
                self.banner = Some(text.into());
            }
        }
    }

    fn clear_sync_banner(&mut self) {
        if matches!(self.banner.as_deref(), Some(LOADING) | Some(RECONNECT)) {
            self.banner = None;
        }
    }

    fn nudge_gain(&mut self, id: &str, delta: f32) {
        if self.dead {
            return;
        }
        let current = self
            .pending_gains
            .get(id)
            .map(|pending| pending.value)
            .or_else(|| {
                self.audio
                    .iter()
                    .find(|channel| channel.id == id)
                    .map(|channel| channel.gain)
            })
            .unwrap_or(0.0);
        let value = (current + delta).clamp(0.0, 1.0);
        self.pending_gains.insert(
            id.into(),
            Pending {
                value,
                queued: false,
            },
        );
        self.banner = Some(SYNC.into());
    }

    fn toggle_mute(&mut self, id: &str) {
        if self.dead {
            return;
        }
        let current = self
            .pending_mutes
            .get(id)
            .map(|pending| pending.value)
            .or_else(|| {
                self.audio
                    .iter()
                    .find(|channel| channel.id == id)
                    .map(|channel| channel.muted)
            })
            .unwrap_or(false);
        self.pending_mutes.insert(
            id.into(),
            Pending {
                value: !current,
                queued: false,
            },
        );
        self.banner = Some(SYNC.into());
    }

    fn shown_gain(&self, channel: &AudioChannel) -> f32 {
        self.pending_gains
            .get(&channel.id)
            .map(|pending| pending.value)
            .unwrap_or(channel.gain)
    }

    fn shown_muted(&self, channel: &AudioChannel) -> bool {
        self.pending_mutes
            .get(&channel.id)
            .map(|pending| pending.value)
            .unwrap_or(channel.muted)
    }
}

impl Render for Console {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.pump();
        window.request_animation_frame();
        let preview_frame = self.frames.preview.load_full();
        let program_frame = self.frames.program.load_full();
        let meters = self.meters.load_full();
        let preview_view = self.preview.clone();
        let program_view = self.program.clone();
        let top = self.top_bar(window, cx);
        let probe = self.probe_bar(window);
        let banner = self.banner_bar();
        let preview = self.monitor("PREVIEW", PREVIEW, &preview_view, &preview_frame, cx);
        let program = self.monitor("PROGRAMA", PROGRAM, &program_view, &program_frame, cx);
        let audio = self.audio_panel(&meters, cx);
        let cards = self.card_row(cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(CANVAS))
            .text_color(rgb(TEXT))
            .text_base()
            .child(top)
            .child(probe)
            .child(banner)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .gap(px(16.))
                    .p(px(16.))
                    .child(preview)
                    .child(program)
                    .child(audio),
            )
            .child(cards)
    }
}

impl Console {
    fn top_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let project = if self.project_name.is_empty() {
            "sin proyecto".to_string()
        } else {
            self.project_name.clone()
        };
        let fullscreen_label = if window.is_fullscreen() {
            "Salir de pantalla completa"
        } else {
            "Pantalla completa"
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .px(px(16.))
            .h(px(56.))
            .gap(px(12.))
            .bg(rgb(PANEL))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child("Iglesia Hub"),
            )
            .child(div().text_color(rgb(MUTED)).child(project))
            .child(div().text_color(rgb(MUTED)).child(self.output_line()))
            .child(
                div()
                    .id("fullscreen")
                    .min_h(px(44.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(CARD))
                    .child(fullscreen_label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, window, cx| {
                            window.toggle_fullscreen();
                            cx.notify();
                        }),
                    ),
            )
            .into_any_element()
    }

    fn probe_bar(&self, window: &Window) -> gpui::AnyElement {
        let scale = window.scale_factor();
        let logical = window.viewport_size();
        let logical_w = f32::from(logical.width);
        let logical_h = f32::from(logical.height);
        let physical_w = logical_w * scale;
        let physical_h = logical_h * scale;
        let dpi = scale * 96.0;
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(16.))
            .py(px(8.))
            .w_full()
            .bg(rgb(PANEL))
            .text_color(rgb(TEXT))
            .text_lg()
            .child("Toolkit: GPUI")
            .child(format!("Renderer: {RENDERER}"))
            .child(format!("Escala: {scale:.2}    DPI: {dpi:.0}"))
            .child(format!("Lógicos: {logical_w:.0} × {logical_h:.0} px"))
            .child(format!("Físicos: {physical_w:.0} × {physical_h:.0} px"))
            .into_any_element()
    }

    fn output_line(&self) -> String {
        if self.outputs.is_empty() {
            return self.stage_name.clone();
        }
        self.outputs
            .iter()
            .map(|output| {
                let state = if output.displaced {
                    "desplazada"
                } else if output.connected {
                    "conectada"
                } else {
                    "sin señal"
                };
                format!("{} ({}) {state}", output.name, kind_name(output.kind))
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }

    fn banner_bar(&self) -> gpui::AnyElement {
        let text = self.banner.clone().unwrap_or_default();
        let visible = self.banner.is_some();
        div()
            .h(px(36.))
            .px(px(16.))
            .flex()
            .items_center()
            .bg(rgb(if visible { 0x3a2a1c } else { CANVAS }))
            .text_color(rgb(if visible { PREVIEW } else { CANVAS }))
            .child(text)
            .into_any_element()
    }

    fn monitor(
        &self,
        label: &str,
        accent: u32,
        view: &BusView,
        frame: &Frame,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let index = if view.count == 0 {
            "vacío".to_string()
        } else {
            format!("slide {} de {}", view.index + 1, view.count)
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .gap(px(8.))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(accent))
                    .child(label.to_string()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(220.))
                    .p(px(16.))
                    .rounded_xl()
                    .bg(rgb(frame.color))
                    .border_2()
                    .border_color(rgb(accent))
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(MUTED))
                            .child(frame.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .text_2xl()
                            .children(frame.lines.iter().cloned()),
                    )
                    .child(div().text_sm().text_color(rgb(MUTED)).child(index)),
            )
            .child(self.monitor_actions(label, cx))
            .into_any_element()
    }

    fn monitor_actions(&self, label: &str, cx: &mut Context<Self>) -> gpui::AnyElement {
        if label == "PREVIEW" {
            div()
                .flex()
                .flex_row()
                .gap(px(8.))
                .child(
                    self.action("prev", "Anterior", self.dead, cx, |console, cx| {
                        console.send_discrete(|engine| engine.advance(-1));
                        cx.notify();
                    }),
                )
                .child(
                    self.action("next", "Siguiente", self.dead, cx, |console, cx| {
                        console.send_discrete(|engine| engine.advance(1));
                        cx.notify();
                    }),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_row()
                .gap(px(8.))
                .child(
                    self.action("take", "Al aire", self.dead, cx, |console, cx| {
                        console.send_discrete(|engine| engine.take());
                        cx.notify();
                    }),
                )
                .child(
                    self.action("fade", "Fundido", self.dead, cx, |console, cx| {
                        console.send_discrete(|engine| engine.fade(500));
                        cx.notify();
                    }),
                )
                .into_any_element()
        }
    }

    fn action(
        &self,
        id: &'static str,
        label: &'static str,
        disabled: bool,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Console, &mut Context<Console>) + 'static,
    ) -> gpui::AnyElement {
        let accent = if id == "take" { PROGRAM } else { CARD };
        let button = div()
            .id(id)
            .flex()
            .flex_1()
            .min_h(px(56.))
            .px(px(12.))
            .rounded_lg()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(rgb(accent))
            .border_1()
            .border_color(rgb(LINE))
            .font_weight(gpui::FontWeight::BOLD)
            .child(label)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |console, _, _, cx| {
                    if console.dead {
                        return;
                    }
                    on_click(console, cx);
                }),
            );
        if disabled {
            button.opacity(0.4).into_any_element()
        } else {
            button.into_any_element()
        }
    }

    fn audio_panel(&mut self, meters: &[Meter], cx: &mut Context<Self>) -> gpui::AnyElement {
        let channels = self.audio.clone();
        let faders: Vec<_> = channels
            .iter()
            .map(|channel| self.fader(channel, meters, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .w(px(240.))
            .gap(px(12.))
            .p(px(12.))
            .rounded_xl()
            .bg(rgb(PANEL))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(MUTED))
                    .child("AUDIO"),
            )
            .children(faders)
            .child(
                self.action("verse", "Juan 3:16", self.dead, cx, |console, cx| {
                    console.send_discrete(|engine| {
                        engine.bible_query("demo".into(), "Juan 3:16".into())
                    });
                    cx.notify();
                }),
            )
            .into_any_element()
    }

    fn fader(
        &self,
        channel: &AudioChannel,
        meters: &[Meter],
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let gain = self.shown_gain(channel);
        let muted = self.shown_muted(channel);
        let level = if muted {
            0.0
        } else {
            meters
                .iter()
                .find(|meter| meter.id == channel.id)
                .map(|meter| meter.level)
                .unwrap_or(0.0)
        };
        let id = channel.id.clone();
        let down_id = channel.id.clone();
        let mute_id = channel.id.clone();
        let percent = (gain * 100.0).round() as i32;
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .child(channel.name.clone())
                    .child(format!("{percent}%")),
            )
            .child(
                div()
                    .w_full()
                    .h(px(8.))
                    .rounded_full()
                    .bg(rgb(CANVAS))
                    .child(
                        div()
                            .h(px(8.))
                            .w(px(160.0 * level))
                            .rounded_full()
                            .bg(rgb(if muted { MUTED } else { PREVIEW })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(8.))
                    .child(
                        self.small(format!("minus-{id}"), "−", cx, move |console, cx| {
                            console.nudge_gain(&id, -0.1);
                            cx.notify();
                        }),
                    )
                    .child(
                        self.small(format!("plus-{down_id}"), "+", cx, move |console, cx| {
                            console.nudge_gain(&down_id, 0.1);
                            cx.notify();
                        }),
                    )
                    .child(self.small(
                        format!("mute-{mute_id}"),
                        if muted { "activar" } else { "mute" },
                        cx,
                        move |console, cx| {
                            console.toggle_mute(&mute_id);
                            cx.notify();
                        },
                    )),
            )
            .into_any_element()
    }

    fn small(
        &self,
        id: String,
        label: &str,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Console, &mut Context<Console>) + 'static,
    ) -> gpui::AnyElement {
        let label = label.to_string();
        let disabled = self.dead;
        let button = div()
            .id(SharedString::from(id))
            .min_h(px(44.))
            .px(px(8.))
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .rounded_md()
            .cursor_pointer()
            .bg(rgb(CARD))
            .child(label)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |console, _, _, cx| {
                    if console.dead {
                        return;
                    }
                    on_click(console, cx);
                }),
            );
        if disabled {
            button.opacity(0.4).into_any_element()
        } else {
            button.into_any_element()
        }
    }

    fn card_row(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let sources = self.sources.clone();
        let cards: Vec<_> = sources.iter().map(|card| self.card(card, cx)).collect();
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(12.))
            .p(px(16.))
            .bg(rgb(PANEL))
            .border_t_1()
            .border_color(rgb(LINE))
            .children(cards)
            .into_any_element()
    }

    fn card(&self, card: &SourceCard, cx: &mut Context<Self>) -> gpui::AnyElement {
        let selected = self.preview.source_id.as_deref() == Some(card.id.as_str());
        let id = card.id.clone();
        div()
            .id(SharedString::from(card.id.clone()))
            .w(px(180.))
            .min_h(px(88.))
            .p(px(12.))
            .rounded_lg()
            .cursor_pointer()
            .flex()
            .flex_col()
            .justify_between()
            .bg(rgb(if selected { 0x3a3424 } else { CARD }))
            .border_1()
            .border_color(rgb(if selected { PREVIEW } else { LINE }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |console, _, _, cx| {
                    if console.dead {
                        return;
                    }
                    let item = id.clone();
                    console.send_discrete(|engine| engine.select_item(item));
                    cx.notify();
                }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(kind_label(card.kind)),
            )
            .child(div().text_lg().child(card.title.clone()))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(card.subtitle.clone()),
            )
            .into_any_element()
    }
}

fn empty_view() -> BusView {
    BusView {
        source_id: None,
        title: "Vacío".into(),
        lines: Vec::new(),
        index: 0,
        count: 0,
    }
}

fn kind_name(kind: OutputKind) -> &'static str {
    match kind {
        OutputKind::Audience => "público",
        OutputKind::Stage => "escenario",
    }
}

fn kind_label(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::Song => "CANCIÓN",
        SourceKind::Scripture => "VERSÍCULO",
        SourceKind::Image => "IMAGEN",
        SourceKind::Video => "VIDEO",
        SourceKind::Black => "NEGRO",
        SourceKind::Logo => "LOGO",
    }
}
