//! Ventana de la consola. Pinta [`crate::state::ConsoleState`] y la
//! biblioteca de [`crate::library`]. No hay motor, ni cola, ni frames del
//! actor. La carga de un show o una biblia corre en el executor de fondo.
//! El fundido pide un cuadro
//! mientras dura. El medidor es otra vista y se avisa solo, a `METER_HZ`, si hay
//! señal. GPUI marca sucios a los ancestros de esa vista, así que la raíz es
//! un contenedor fino: el header, el escenario y los faders quedan cacheados
//! y no contienen al medidor.

use std::collections::HashSet;
use std::io::Write;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use camino::Utf8PathBuf;
use gpui::{
    AnyElement, AnyView, App, Application, Bounds, Context, DisplayId, Entity, FocusHandle,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    StyleRefinement, TitlebarOptions, WeakEntity, Window, WindowBounds, WindowHandle,
    WindowOptions, canvas, div, prelude::*, px, rgb, size,
};

use ih_store::SearchIndex;

use crate::library::{Apply, Choice, ItemKind, Library, Phase};
mod bible;
mod document;
mod editor;
mod folders;
mod imports;
mod media;
mod preview;
mod projects;
use crate::size::{WindowMode, WindowSize};
use crate::state::{
    ConsoleState, Layer, METER_BAR_PX, METER_TICK, Mixer, Monitor, Picture, format_db,
    meter_bar_px, meter_bars_moved,
};
use editor::EditorWindow;
use projects::ProjectPanel;

const CANVAS: u32 = 0x10131c;
const PANEL: u32 = 0x191f2c;
const CARD: u32 = 0x242d3e;
const LINE: u32 = 0x384457;
const TEXT: u32 = 0xf2f3f5;
const MUTED: u32 = 0xa8aeb8;
const PREVIEW: u32 = 0x7bd9e8;
const PROGRAM: u32 = 0xff817e;
const INK: u32 = 0x12141a;

const TRACK: f32 = 68.0;

/// Alto de los tres faders: dos líneas de 18, tres separaciones de 8, la
/// pista y el botón de 44. El cache usa este alto fijo: en un acierto GPUI
/// no vuelve a medir el contenido.
const FADER_COL_H: f32 = 14.0 + 4.0 + TRACK;

struct ProjectionOutput {
    window: WindowHandle<Projection>,
    assigned_display: Option<DisplayId>,
}

pub struct Console {
    state: ConsoleState,
    projects: ProjectPanel,
    library: Library,
    folder_epoch: u64,
    folder_pending: bool,
    import_pending: bool,
    import_status: Option<String>,
    folder_error: Option<String>,
    focus: FocusHandle,
    outputs: Vec<ProjectionOutput>,
    choosing_display: bool,
    editor: Option<WindowHandle<EditorWindow>>,
    scripture: Option<WindowHandle<bible::ScriptureWindow>>,
    bible_open_pending: bool,
    editor_error: Option<String>,
    output_error: Option<String>,
    media_pending: bool,
    media_open_error: Option<String>,
    media_notice: Option<String>,
    video: Option<gpui::Task<()>>,
    program_pixels: Option<Arc<gpui::RenderImage>>,
    program_surface: Entity<VideoSurface>,
    preview_video: preview::PreviewVideo,
    preview_surface: Entity<VideoSurface>,
    document: document::DocumentPreview,
    session_media: Vec<Monitor>,
    source_kind: Option<ItemKind>,
    video_error: Option<String>,
    audio: Option<gpui::Task<()>>,
    track_gain: ih_media::TrackGain,
    remote: Option<ih_net::Remote>,
    osc: Option<ih_net::Osc>,
    osc_error: Option<String>,
    #[cfg(windows)]
    midi: Result<Option<ih_net::Midi>, String>,
    remote_error: Option<String>,
    audio_error: Option<String>,
    search_focus: FocusHandle,
    search_text: String,
    search_index: Option<SearchIndex>,
    search_pending: bool,
    search_epoch: u64,
    search_result: Option<Result<HashSet<String>, String>>,
    armed: bool,
    started: Instant,
    grab: Option<(usize, Bounds<Pixels>)>,
    header: Entity<Header>,
    board: Entity<Board>,
    sources: Entity<Sources>,
    faders: Entity<Faders>,
    meter: Entity<Vu>,
}

struct Header {
    console: WeakEntity<Console>,
}

struct Board {
    console: WeakEntity<Console>,
}

struct Sources {
    console: WeakEntity<Console>,
}

struct Faders {
    console: WeakEntity<Console>,
}

struct Vu {
    gain: ih_media::TrackGain,
    active: bool,
    ticking: bool,
    shown: [i32; 2],
}

pub fn run(window_size: WindowSize, mode: WindowMode, data: Option<Utf8PathBuf>) {
    Application::new().run(move |cx: &mut App| {
        let options = window_options(window_size, cx);
        match mode {
            WindowMode::Empty => {
                cx.open_window(options, |_, cx| cx.new(|_cx| Empty))
                    .expect("abrir la ventana vacía");
            }
            WindowMode::Pulse => {
                cx.open_window(options, |_, cx| cx.new(Pulse::new))
                    .expect("abrir la ventana de pulso");
            }
            WindowMode::Console | WindowMode::Muted => {
                let muted = mode == WindowMode::Muted;
                cx.open_window(options, move |_, cx| {
                    cx.new(move |cx| Console::new(cx, muted, data))
                })
                .expect("abrir la ventana de la consola");
            }
        }
        cx.activate(true);
    });
}

fn window_options(window_size: WindowSize, cx: &mut App) -> WindowOptions {
    let bounds = Bounds::centered(
        None,
        size(px(window_size.width as f32), px(window_size.height as f32)),
        cx,
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Iglesia Hub".into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

struct Empty;

fn frame_trace_enabled(value: Option<&str>) -> bool {
    value == Some("1")
}

fn frame_trace() -> bool {
    static TRACE: OnceLock<bool> = OnceLock::new();
    *TRACE.get_or_init(|| frame_trace_enabled(std::env::var("IH_FRAME_TRACE").ok().as_deref()))
}

fn write_frame(enabled: bool, tag: u8, out: &mut impl Write) {
    if !enabled {
        return;
    }
    let _ = out.write_all(&[tag, b'\n']);
    let _ = out.flush();
}

fn note_frame(tag: u8) {
    if !frame_trace() {
        return;
    }
    let mut out = std::io::stdout().lock();
    write_frame(true, tag, &mut out);
}

impl Render for Empty {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        note_frame(b'F');
        div().size_full().bg(rgb(CANVAS))
    }
}

struct Pulse;

impl Pulse {
    fn new(cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(METER_TICK).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        Self
    }
}

impl Render for Pulse {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        note_frame(b'F');
        div().size_full().bg(rgb(CANVAS))
    }
}

fn open_library(data: Option<Utf8PathBuf>) -> Library {
    let Some(path) = crate::library::resolve_folder(data.or_else(folders::remembered_folder))
    else {
        return Library::unopened(Utf8PathBuf::from("."), "no hay carpeta de datos".to_owned());
    };
    match Library::open(&path) {
        Ok(library) => library,
        Err(error) => Library::unopened(path, error.to_string()),
    }
}

impl Console {
    fn new(cx: &mut Context<Self>, muted: bool, data: Option<Utf8PathBuf>) -> Self {
        let library = open_library(data);
        let projects = ProjectPanel::new(library.project_choices());
        let console = cx.weak_entity();
        let header = cx.new(|_| Header {
            console: console.clone(),
        });
        let board = cx.new(|_| Board {
            console: console.clone(),
        });
        let faders = cx.new(|_| Faders { console });
        let mut state = ConsoleState::new(Vec::new());
        if muted {
            state.mute_all();
        }
        let (remote, remote_error) = match std::env::var("IH_REMOTE_PORT") {
            Ok(port) => match port
                .parse()
                .map_err(|error: std::num::ParseIntError| error.to_string())
                .and_then(|port| {
                    let remote = match std::env::var("IH_REMOTE_BIND") {
                        Ok(address) => {
                            let address = address
                                .parse()
                                .map_err(|error: std::net::AddrParseError| error.to_string())?;
                            ih_net::Remote::start_lan(address, port)
                        }
                        Err(std::env::VarError::NotPresent) => ih_net::Remote::start(port),
                        Err(error) => return Err(error.to_string()),
                    };
                    remote.map_err(|error| error.to_string())
                }) {
                Ok((remote, actions)) => {
                    Self::listen_remote(actions, cx);
                    remote.update(remote_stage(&state));
                    (Some(remote), None)
                }
                Err(error) => (
                    None,
                    Some(format!("No se pudo iniciar el control web: {error}")),
                ),
            },
            Err(_) => (None, None),
        };
        let (osc, osc_error) = match std::env::var("IH_OSC_PORT") {
            Ok(port) => match port
                .parse::<u16>()
                .map_err(|error| error.to_string())
                .and_then(|port| ih_net::Osc::start(port).map_err(|error| error.to_string()))
            {
                Ok((osc, actions)) => {
                    Self::listen_remote(actions, cx);
                    (Some(osc), None)
                }
                Err(error) => (
                    None,
                    Some(format!("No se pudo iniciar el control OSC: {error}")),
                ),
            },
            Err(_) => (None, None),
        };
        #[cfg(windows)]
        let midi = match std::env::var("IH_MIDI_INPUT") {
            Ok(index) => index
                .parse::<usize>()
                .map_err(|error| error.to_string())
                .and_then(ih_net::Midi::start)
                .map(|(midi, actions)| {
                    Self::listen_remote(actions, cx);
                    Some(midi)
                }),
            Err(std::env::VarError::NotPresent) => Ok(None),
            Err(error) => Err(error.to_string()),
        };
        cx.on_release(|console, cx| {
            for output in console.outputs.drain(..) {
                let _ = output
                    .window
                    .update(cx, |_, window, _| window.remove_window());
            }
            if let Some(editor) = console.editor.take() {
                let _ = editor.update(cx, |_, window, _| window.remove_window());
            }
            if let Some(scripture) = console.scripture.take() {
                let _ = scripture.update(cx, |_, window, _| window.remove_window());
            }
        })
        .detach();
        cx.spawn(async |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this
                    .update(cx, |console, cx| console.check_output_displays(cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let track_gain = ih_media::TrackGain::default();
        track_gain.set(state.mixer().channels()[0].effective());
        let meter = cx.new(|_| Vu::new(track_gain.clone()));
        Self {
            state,
            projects,
            library,
            folder_epoch: 0,
            folder_pending: false,
            import_pending: false,
            import_status: None,
            folder_error: None,
            focus: cx.focus_handle(),
            outputs: Vec::new(),
            choosing_display: false,
            media_pending: false,
            media_open_error: None,
            media_notice: None,
            video: None,
            program_pixels: None,
            program_surface: cx.new(|_| VideoSurface::default()),
            preview_video: preview::PreviewVideo::default(),
            preview_surface: cx.new(|_| VideoSurface::default()),
            document: document::DocumentPreview::new(cx),
            session_media: Vec::new(),
            source_kind: None,
            video_error: None,
            editor: None,
            scripture: None,
            bible_open_pending: false,
            editor_error: None,
            output_error: None,
            audio: None,
            track_gain,
            remote,
            remote_error,
            osc,
            osc_error,
            #[cfg(windows)]
            midi,
            audio_error: None,
            search_focus: cx.focus_handle(),
            search_text: String::new(),
            search_index: None,
            search_pending: false,
            search_epoch: 0,
            search_result: None,
            armed: false,
            started: Instant::now(),
            grab: None,
            header,
            board,
            sources: {
                let console = cx.weak_entity();
                cx.new(|_| Sources { console })
            },
            faders,
            meter,
        }
    }

    fn listen_remote(
        mut actions: tokio::sync::mpsc::Receiver<ih_net::Action>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            while let Some(action) = actions.recv().await {
                if this
                    .update(cx, |console, cx| {
                        match action {
                            ih_net::Action::Previous | ih_net::Action::Next => {
                                let previous = action == ih_net::Action::Previous;
                                if matches!(
                                    console.state.preview_monitor(),
                                    Monitor::Document { .. }
                                ) {
                                    console.step_document(if previous { -1 } else { 1 }, cx);
                                } else if console.projects.is_active() {
                                    let direction = if previous {
                                        ih_core::Direction::Previous
                                    } else {
                                        ih_core::Direction::Next
                                    };
                                    console.step_project(direction, cx);
                                } else if previous {
                                    console.state.preview_prev();
                                } else {
                                    console.state.preview_next();
                                }
                            }
                            ih_net::Action::Take => {
                                console.take_preview(cx);
                            }
                            ih_net::Action::Black => console.clear_program(),
                        }
                        console.wake_stage(cx);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    fn drag_fader(&mut self, index: usize, bounds: &Bounds<Pixels>, at: Point<Pixels>) {
        let height = bounds.size.height;
        let ratio = if height == px(0.) {
            0.0
        } else {
            (at.y - bounds.origin.y) / height
        };
        self.state.set_fader(index, Mixer::level_from_track(ratio));
        self.track_gain
            .set(self.state.mixer().channels()[0].effective());
    }

    fn arm(&mut self, window: &mut Window) {
        if self.armed {
            return;
        }
        self.armed = true;
        let focus = self.focus.clone();
        window.on_next_frame(move |window, _| {
            focus.focus(window);
        });
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.key == "o" && key.modifiers.control {
            self.choose_folder(cx);
            cx.stop_propagation();
            return;
        }
        if key.key == "f" && key.modifiers.control && self.library.data_path().is_some() {
            self.source_kind = Some(ItemKind::Show);
            self.search_focus.focus(window);
            self.wake_stage(cx);
            cx.stop_propagation();
            return;
        }
        let clear_search = key.key == "escape" && !self.search_text.is_empty();
        if clear_search || (self.search_focus.is_focused(window) && key.key != "tab") {
            self.on_search_key(event, window, cx);
            cx.stop_propagation();
            return;
        }
        if event.keystroke.modifiers.modified() {
            return;
        }
        if matches!(self.state.preview_monitor(), Monitor::Document { .. }) {
            match key.key.as_str() {
                "left" => self.step_document(-1, cx),
                "right" => self.step_document(1, cx),
                _ => {}
            }
            return;
        }
        if self.projects.is_active() {
            let direction = match key.key.as_str() {
                "left" => Some(ih_core::Direction::Previous),
                "right" => Some(ih_core::Direction::Next),
                _ => None,
            };
            if let Some(direction) = direction {
                self.step_project(direction, cx);
                return;
            }
        }
        let moved = match event.keystroke.key.as_str() {
            "left" => self.state.preview_prev(),
            "right" => self.state.preview_next(),
            _ => false,
        };
        if moved {
            self.focus.focus(window);
            self.wake_stage(cx);
            cx.notify();
        }
    }

    fn on_search_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        match key.key.as_str() {
            "enter" => {
                self.submit_search(cx);
                return;
            }
            "escape" => {
                self.search_text.clear();
                self.focus.focus(window);
            }
            "backspace" => {
                self.search_text.pop();
            }
            "v" if key.modifiers.control || key.modifiers.platform => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.search_text
                        .extend(text.chars().filter(|c| !c.is_control()));
                }
            }
            _ if !key.modifiers.control && !key.modifiers.platform => {
                if let Some(text) = &key.key_char {
                    self.search_text
                        .extend(text.chars().filter(|c| !c.is_control()));
                }
            }
            _ => return,
        }
        self.search_result = None;
        self.wake_stage(cx);
        cx.notify();
    }

    fn submit_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search_text.trim().to_owned();
        let Some(path) = self.library.data_path().map(ToOwned::to_owned) else {
            return;
        };
        if query.is_empty() || self.search_pending {
            return;
        }
        if self.source_kind == Some(ItemKind::Bible) {
            self.source_kind = Some(ItemKind::Show);
        }
        self.search_pending = true;
        self.search_result = None;
        let index = self.search_index.take();
        let epoch = self.search_epoch;
        self.wake_stage(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let task = cx.background_executor().spawn(async move {
                let index = match index {
                    Some(index) => Ok(index),
                    None => SearchIndex::in_memory(&path),
                };
                let result = index
                    .as_ref()
                    .map_err(ToString::to_string)
                    .and_then(|index| index.search(&query).map_err(|error| error.to_string()))
                    .map(|hits| hits.into_iter().map(|hit| hit.id).collect());
                (index.ok(), result, query)
            });
            let (index, result, query) = task.await;
            this.update(cx, |console, cx| {
                console.search_pending = false;
                if console.search_epoch == epoch {
                    console.search_index = index;
                    if console.search_text.trim() == query {
                        console.search_result = Some(result);
                    }
                }
                console.wake_stage(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn on_card(
        &mut self,
        index: usize,
        clicks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.projects.is_pending() {
            return;
        }
        self.projects.leave();
        let take = clicks >= 2;
        match self.library.select(index, take) {
            Choice::Ignored | Choice::Kept => {}
            Choice::Load(job) => {
                self.state.clear_preview();
                self.spawn_load(job, cx);
            }
            Choice::TakeNow => {
                self.take_preview(cx);
            }
            Choice::Unloadable => {
                self.state.clear_preview();
            }
        }
        self.focus.focus(window);
        self.wake_stage(cx);
        cx.notify();
    }

    fn spawn_load(&mut self, job: crate::library::LoadJob, cx: &mut Context<Self>) {
        let epoch = self.folder_epoch;
        cx.spawn(async move |this, cx| {
            let task = cx
                .background_executor()
                .spawn(async move { Library::fetch(job) });
            let result = task.await;
            let _ = this.update(cx, |console, cx| {
                if console.folder_epoch == epoch {
                    console.finish_load(result, cx);
                }
            });
        })
        .detach();
    }

    fn finish_load(&mut self, result: crate::library::FetchResult, cx: &mut Context<Self>) {
        match self.library.apply(result) {
            Apply::Dropped => {}
            Apply::Loaded { take } => {
                if let Some(piece) = self.library.playback() {
                    self.state.install_preview(piece);
                    if take {
                        self.take_preview(cx);
                    }
                }
                self.wake_stage(cx);
                cx.notify();
            }
            Apply::Failed => {
                self.state.clear_preview();
                self.wake_stage(cx);
                cx.notify();
            }
        }
    }

    fn on_take(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.outputs
            .retain(|output| output.window.update(cx, |_, _, _| ()).is_ok());
        if self.take_preview(cx)
            && self.outputs.is_empty()
            && let Some(console_display) = window.display(cx)
        {
            let mut external = cx
                .displays()
                .into_iter()
                .filter(|display| display.id() != console_display.id());
            if let (Some(display), None) = (external.next(), external.next()) {
                self.open_output(false, Some(display.id()), cx);
            }
        }
        self.focus.focus(window);
        self.wake_stage(cx);
        cx.notify();
    }

    fn take_preview(&mut self, cx: &mut Context<Self>) -> bool {
        let document = if matches!(self.state.preview_monitor(), Monitor::Document { .. }) {
            let Some(pixels) = self.document_pixels(cx) else {
                return false;
            };
            Some(pixels)
        } else {
            None
        };
        if self.projects.is_pending() || !self.state.take_at(self.elapsed()) {
            return false;
        }
        if self.preview_video.playing {
            self.toggle_video_preview(cx);
        }
        if self.projects.is_active() {
            self.library.clear_aired();
        } else {
            self.library.mark_on_air();
        }

        self.video = None;
        self.program_pixels = document;
        self.video_error = None;
        if let Monitor::Video(path) = self.state.program_monitor() {
            let gain = self.track_gain.clone();
            self.video = Some(cx.spawn(async move |this, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { ih_media::VideoPlayback::open_with_gain(&path, gain) })
                    .await;
                let (playback, mut updates) = match result {
                    Ok(result) => result,
                    Err(error) => {
                        let _ = this.update(cx, |console, cx| {
                            console.video_failed(error.to_string(), cx)
                        });
                        return;
                    }
                };
                if let Some(warning) = playback.audio_warning() {
                    let _ = this.update(cx, |console, cx| {
                        console.audio_error = Some(warning.to_owned());
                        console.wake_stage(cx);
                        cx.notify();
                    });
                }
                while updates.changed().await.is_ok() {
                    let update = updates.borrow_and_update().clone();
                    if this
                        .update(cx, |console, cx| match update {
                            Some(ih_media::VideoUpdate::Frame(bytes)) => {
                                if let Some(frame) = video_image(&bytes) {
                                    console.program_pixels = Some(frame);
                                    console.wake_outputs(cx);
                                }
                            }
                            Some(ih_media::VideoUpdate::Failed(error)) => {
                                console.video_failed(error, cx)
                            }
                            Some(ih_media::VideoUpdate::AudioFailed(error)) => {
                                console.audio_failed(error, cx)
                            }
                            Some(
                                ih_media::VideoUpdate::Finished
                                | ih_media::VideoUpdate::PreviewFrame { .. },
                            )
                            | None => {}
                        })
                        .is_err()
                    {
                        return;
                    }
                }
            }));
        }
        self.audio = None;
        self.audio_error = None;
        if let Monitor::Audio(path) = self.state.program_monitor() {
            let gain = self.track_gain.clone();
            self.audio = Some(cx.spawn(async move |this, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { ih_media::AudioPlayback::open_with_gain(&path, gain) })
                    .await;
                let mut player = match result {
                    Ok(player) => player,
                    Err(error) => {
                        let _ = this.update(cx, |console, cx| {
                            console.audio_failed(error.to_string(), cx)
                        });
                        return;
                    }
                };
                loop {
                    match player.status() {
                        Ok(Some(status)) if status.success() => return,
                        Ok(Some(status)) => {
                            let _ = this.update(cx, |console, cx| {
                                console.audio_failed(status.to_string(), cx)
                            });
                            return;
                        }
                        Err(error) => {
                            let _ = this.update(cx, |console, cx| {
                                console.audio_failed(error.to_string(), cx)
                            });
                            return;
                        }
                        Ok(None) => {
                            cx.background_executor()
                                .timer(Duration::from_millis(100))
                                .await
                        }
                    }
                }
            }));
        }
        true
    }

    fn video_failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.video_error = Some(format!("No se pudo reproducir el video: {error}"));
        self.program_pixels = None;
        self.wake_stage(cx);
        cx.notify();
    }

    fn audio_failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.audio_error = Some(format!("No se pudo reproducir el audio: {error}"));
        self.wake_stage(cx);
        cx.notify();
    }

    fn on_clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_program();
        self.focus.focus(window);
        self.wake_stage(cx);
        cx.notify();
    }

    fn clear_program(&mut self) {
        self.video = None;
        self.program_pixels = None;
        self.video_error = None;
        self.audio = None;
        self.audio_error = None;
        self.state.clear_at(self.elapsed());
        self.library.clear_aired();
    }

    fn check_output_displays(&mut self, cx: &mut Context<Self>) {
        if self.outputs.is_empty() {
            return;
        }
        let displays = cx.displays();
        let count = self.outputs.len();
        let mut disconnected = false;
        self.outputs.retain(|output| {
            let missing = output
                .assigned_display
                .is_some_and(|id| !displays.iter().any(|display| display.id() == id));
            // Windows can move the fullscreen window onto the console display.
            if missing {
                disconnected = true;
                let _ = output
                    .window
                    .update(cx, |_, window, _| window.remove_window());
            }
            !missing && output.window.update(cx, |_, _, _| ()).is_ok()
        });
        if self.outputs.len() != count {
            if disconnected {
                self.output_error = Some("Se desconectó una pantalla de proyección.".to_owned());
            }
            self.wake_stage(cx);
            cx.notify();
        }
    }

    fn open_output(&mut self, another: bool, display: Option<DisplayId>, cx: &mut Context<Self>) {
        self.outputs
            .retain(|output| output.window.update(cx, |_, _, _| ()).is_ok());
        if !another && let Some(output) = self.outputs.first() {
            let _ = output.window.update(cx, |projection, window, _| {
                window.activate_window();
                projection.focus.focus(window);
            });
            return;
        }

        let display = if let Some(id) = display {
            self.choosing_display = false;
            let Some(display) = cx.displays().into_iter().find(|display| display.id() == id) else {
                self.output_error = Some("El monitor seleccionado se desconectó.".to_owned());
                self.wake_stage(cx);
                cx.notify();
                return;
            };
            Some(display)
        } else {
            None
        };
        let monitor = self.state.program_monitor();
        let frame = self.program_pixels.clone();
        let mut options = window_options(
            WindowSize {
                width: 960,
                height: 540,
            },
            cx,
        );
        let assigned_display = display.as_ref().map(|display| display.id());
        if let Some(display) = display {
            let id = display.id();
            let available = display.bounds().size;
            let restore_size = size(
                available.width.min(px(960.)),
                available.height.min(px(540.)),
            );
            options.display_id = Some(id);
            options.window_bounds = Some(WindowBounds::Fullscreen(Bounds::centered(
                Some(id),
                restore_size,
                cx,
            )));
            options.focus = false;
            options.titlebar = None;
        }
        if let Some(titlebar) = &mut options.titlebar {
            let title = if self.outputs.is_empty() {
                "Iglesia Hub · Proyección".to_owned()
            } else {
                format!("Iglesia Hub · Proyección {}", self.outputs.len() + 1)
            };
            titlebar.title = Some(title.into());
        }
        match cx.open_window(options, |window, cx| {
            cx.new(|cx| {
                let focus = cx.focus_handle();
                focus.focus(window);
                Projection {
                    monitor,
                    focus,
                    frame,
                    painted: None,
                }
            })
        }) {
            Ok(handle) => {
                self.outputs.push(ProjectionOutput {
                    window: handle,
                    assigned_display,
                });
                self.output_error = None;
            }
            Err(error) => {
                self.output_error = Some(format!("No se pudo abrir la proyección: {error}"))
            }
        }
        self.wake_stage(cx);
        cx.notify();
    }

    fn wake_stage(&mut self, cx: &mut Context<Self>) {
        self.sync_video_preview(cx);
        self.sync_document_preview(cx);
        self.board.update(cx, |_, cx| cx.notify());
        self.sources.update(cx, |_, cx| cx.notify());
        if let Some(remote) = &self.remote {
            remote.update(remote_stage(&self.state));
        }
        self.wake_outputs(cx);
    }

    fn wake_outputs(&self, cx: &mut Context<Self>) {
        self.program_surface.update(cx, |surface, cx| {
            if surface.frame != self.program_pixels {
                surface.frame.clone_from(&self.program_pixels);
                cx.notify();
            }
        });
        let monitor = self.state.program_monitor();
        for output in &self.outputs {
            let _ = output.window.update(cx, |projection, _, cx| {
                if projection.monitor != monitor || projection.frame != self.program_pixels {
                    projection.monitor.clone_from(&monitor);
                    projection.frame.clone_from(&self.program_pixels);
                    cx.notify();
                }
            });
        }
    }

    fn wake_faders(&self, cx: &mut Context<Self>) {
        self.track_gain
            .set(self.state.mixer().channels()[0].effective());
        self.faders.update(cx, |_, cx| cx.notify());
    }
}

fn video_image(bytes: &[u8]) -> Option<Arc<gpui::RenderImage>> {
    let image = image::RgbaImage::from_raw(ih_media::WIDTH, ih_media::HEIGHT, bytes.to_vec())?;
    Some(Arc::new(gpui::RenderImage::new([image::Frame::new(image)])))
}

fn remote_stage(state: &ConsoleState) -> ih_net::Stage {
    fn describe(monitor: Monitor) -> String {
        match monitor {
            Monitor::Slide { lines, .. } => lines.join("\n"),
            Monitor::Black => "Negro".to_owned(),
            Monitor::Empty => String::new(),
            Monitor::Document { path, page } => format!(
                "{} · Página {}",
                path.file_name().unwrap_or_default().to_string_lossy(),
                page + 1
            ),
            Monitor::Image(path) | Monitor::Video(path) | Monitor::Audio(path) => path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        }
    }
    ih_net::Stage {
        preview: describe(state.preview_monitor()),
        program: describe(state.program_monitor()),
    }
}

#[derive(Default)]
struct VideoSurface {
    frame: Option<Arc<gpui::RenderImage>>,
    painted: Option<Arc<gpui::RenderImage>>,
}

impl Render for VideoSurface {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.painted != self.frame {
            if let Some(previous) = self.painted.take() {
                let _ = window.drop_image(previous);
            }
            self.painted.clone_from(&self.frame);
        }
        div()
            .size_full()
            .bg(rgb(0))
            .flex()
            .items_center()
            .justify_center()
            .when_some(self.frame.clone(), |surface, frame| {
                surface.child(
                    gpui::img(frame)
                        .size_full()
                        .object_fit(gpui::ObjectFit::Contain),
                )
            })
            .when(self.frame.is_none(), |surface| {
                surface.child(
                    div()
                        .text_color(rgb(MUTED))
                        .text_size(px(14.))
                        .child("Cargando imagen…"),
                )
            })
    }
}

struct Projection {
    monitor: Monitor,
    focus: FocusHandle,
    frame: Option<Arc<gpui::RenderImage>>,
    painted: Option<Arc<gpui::RenderImage>>,
}

impl Render for Projection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.painted != self.frame {
            if let Some(previous) = self.painted.take() {
                let _ = window.drop_image(previous);
            }
            self.painted.clone_from(&self.frame);
        }
        let mut output = div()
            .id("proyeccion")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "f11" => window.toggle_fullscreen(),
                    "escape" => window.remove_window(),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .size_full()
            .bg(rgb(0))
            .text_color(rgb(0xffffff))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .p(px(28.));
        if let Monitor::Slide { lines, .. } = &self.monitor {
            let font_size = window.viewport_size().height / 12.;
            output = output
                .text_size(font_size)
                .text_center()
                .children(lines.iter().map(|line| {
                    div().child(if line.is_empty() {
                        " ".to_owned()
                    } else {
                        line.clone()
                    })
                }));
        } else if let Monitor::Image(path) = &self.monitor {
            output = output.child(projected_image(path));
        } else if let Some(frame) = &self.frame {
            output = output.child(
                gpui::img(frame.clone())
                    .size_full()
                    .object_fit(gpui::ObjectFit::Contain),
            );
        }
        output
    }
}

impl Render for Console {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        note_frame(b'F');
        self.arm(window);
        if self.state.picture(self.elapsed()).progress.is_some() {
            window.request_animation_frame();
            let board = self.board.clone();
            window.on_next_frame(move |_, cx| {
                board.update(cx, |_, cx| cx.notify());
            });
        }
        let playing = matches!(
            self.state.program_monitor(),
            Monitor::Video(_) | Monitor::Audio(_)
        );
        self.meter.update(cx, |vu, cx| vu.set_active(playing, cx));
        let header = AnyView::from(self.header.clone()).cached(header_cache_style());
        let stage = AnyView::from(self.board.clone()).cached(stage_cache_style());
        let sources = AnyView::from(self.sources.clone()).cached(stage_cache_style());
        let sidebar = div()
            .w(px(320.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .min_h(px(0.))
            .gap(px(10.))
            .child(sources)
            .child(self.audio_column());
        div()
            .id("consola")
            .track_focus(&self.focus)
            .capture_any_mouse_down(cx.listener(|console, event: &MouseDownEvent, _, _| {
                if event.button == MouseButton::Left {
                    console.grab = None;
                }
            }))
            .on_mouse_move(cx.listener(|console, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    console.move_scrub(event.position, cx);
                } else {
                    console.cancel_scrub(cx);
                }
                if let Some((index, bounds)) = console.grab {
                    if event.pressed_button == Some(MouseButton::Left) {
                        console.drag_fader(index, &bounds, event.position);
                        console.wake_faders(cx);
                    } else {
                        console.grab = None;
                    }
                }
            }))
            .capture_any_mouse_up(cx.listener(|console, event: &MouseUpEvent, _, cx| {
                if event.button == MouseButton::Left {
                    console.finish_scrub(event.position, cx);
                }
                if event.button == MouseButton::Left
                    && let Some((index, bounds)) = console.grab.take()
                {
                    console.drag_fader(index, &bounds, event.position);
                    console.wake_faders(cx);
                }
            }))
            .on_key_down(cx.listener(|console, event: &KeyDownEvent, window, cx| {
                console.on_key(event, window, cx);
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(CANVAS))
            .text_color(rgb(TEXT))
            .text_size(px(14.))
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.))
                    .gap(px(14.))
                    .p(px(16.))
                    .child(stage)
                    .child(sidebar),
            )
    }
}

impl Render for Header {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        note_frame(b'H');
        div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(56.))
            .px(px(24.))
            .gap(px(16.))
            .bg(rgb(PANEL))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .text_size(px(21.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .flex_shrink_0()
                    .child("Iglesia Hub"),
            )
            .child(div().flex_1())
            .child(action_button(
                "abrir-medio",
                "Agregar medios",
                CARD,
                TEXT,
                cx.listener(|header, _: &MouseDownEvent, _, cx| {
                    let _ = header
                        .console
                        .update(cx, |console, cx| console.choose_media(cx));
                }),
            ))
    }
}

impl Console {
    fn stage(&self, now: Duration, cx: &mut Context<Self>) -> AnyElement {
        let source = self.state.preview_monitor();
        let transport = matches!(source, Monitor::Video(_)).then(|| self.preview_transport(cx));
        let surface = if matches!(source, Monitor::Document { .. }) {
            &self.document.surface
        } else {
            &self.preview_surface
        };
        let preview = monitor(&source, surface, transport);
        let program = program_monitor(&self.state.picture(now), &self.program_surface);
        let mut column = div()
            .id("mesa")
            .flex()
            .flex_col()
            .size_full()
            .min_w(px(0.))
            .gap(px(12.))
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.))
                    .child(preview)
                    .child(self.actions(cx))
                    .child(program),
            )
            .children(self.screen_settings(cx));
        if let Monitor::Document { page, .. } = source {
            column = column.child(self.document_controls(page, cx));
        }
        if let Some(error) = &self.preview_video.error {
            column = column.child(div().text_color(rgb(PROGRAM)).child(error.clone()));
        }
        if self.outputs.is_empty() && !matches!(self.state.program_monitor(), Monitor::Black) {
            column = column.child(div().text_color(rgb(MUTED)).child(
                "Programa activo · Conecta un proyector o selecciona una salida en Pantallas.",
            ));
        }
        if let Some(cues) = self.slide_cues(cx) {
            column = column.child(cues);
        }
        if let Some((index, count)) = self.state.preview_media_position() {
            column = column.child(
                div()
                    .text_color(rgb(MUTED))
                    .child(format!("Medio {index} de {count} · ← →")),
            );
        }
        if let Some(notice) = &self.media_notice {
            column = column.child(div().text_color(rgb(MUTED)).child(notice.clone()));
        }
        if self.folder_pending {
            column = column.child("Abriendo carpeta…");
        }
        if let Some(error) = &self.folder_error {
            column = column.child(div().text_color(rgb(PROGRAM)).child(error.clone()));
        }
        if let Some(error) = self
            .output_error
            .as_ref()
            .or(self.media_open_error.as_ref())
            .or(self.editor_error.as_ref())
            .or(self.audio_error.as_ref())
            .or(self.video_error.as_ref())
        {
            column = column.child(div().text_color(rgb(PROGRAM)).child(error.clone()));
        }
        if self.choosing_display {
            if let Some(remote) = &self.remote {
                column = column.child(
                    div()
                        .text_color(rgb(MUTED))
                        .child(format!("Control web · http://{}", remote.address())),
                );
                if let Some(url) = remote.pairing_url() {
                    let stage_url = remote.stage_url();
                    column = column.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(12.))
                            .child(action_button(
                                "copiar-enlace-escenario",
                                "Copiar enlace de escenario",
                                CARD,
                                TEXT,
                                move |_: &MouseDownEvent, _, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        stage_url.clone(),
                                    ));
                                },
                            ))
                            .child(action_button(
                                "copiar-enlace-control",
                                "Copiar enlace de control",
                                CARD,
                                TEXT,
                                move |_: &MouseDownEvent, _, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        url.clone(),
                                    ));
                                },
                            )),
                    );
                }
            }
            if let Some(error) = &self.remote_error {
                column = column.child(div().text_color(rgb(PROGRAM)).child(error.clone()));
            }
            if let Some(osc) = &self.osc {
                column = column.child(
                    div()
                        .text_color(rgb(MUTED))
                        .child(format!("Control OSC · 127.0.0.1:{} (UDP)", osc.port())),
                );
            }
            if let Some(error) = &self.osc_error {
                column = column.child(div().text_color(rgb(PROGRAM)).child(error.clone()));
            }
            #[cfg(windows)]
            match &self.midi {
                Ok(Some(midi)) => {
                    column = column.child(
                        div()
                            .text_color(rgb(MUTED))
                            .child(format!("Control MIDI · {}", midi.name())),
                    );
                }
                Err(error) => {
                    column = column.child(
                        div()
                            .text_color(rgb(PROGRAM))
                            .child(format!("No se pudo iniciar el control MIDI: {error}")),
                    );
                }
                Ok(None) => {}
            }
        }
        column.into_any_element()
    }

    fn sources(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut library = div()
            .size_full()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap(px(8.))
            .p(px(12.))
            .rounded_md()
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(PANEL));
        library = library.child(
            div()
                .text_size(px(16.))
                .font_weight(gpui::FontWeight::BOLD)
                .child("Fuentes"),
        );
        let mut tabs = div().flex().flex_wrap().items_center().gap(px(4.));
        for (index, (kind, label)) in [
            (None, "Medios"),
            (Some(ItemKind::Show), "Presentaciones"),
            (Some(ItemKind::Bible), "Biblias"),
        ]
        .into_iter()
        .enumerate()
        {
            let (fill, ink) = if self.source_kind == kind {
                (PREVIEW, INK)
            } else {
                (CARD, TEXT)
            };
            tabs = tabs.child(action_button(
                ("tipo-fuente", index),
                label,
                fill,
                ink,
                cx.listener(move |console, _: &MouseDownEvent, _, cx| {
                    console.source_kind = kind;
                    console.search_epoch += 1;
                    console.search_result = None;
                    console.search_text.clear();
                    console.wake_stage(cx);
                    cx.notify();
                }),
            ));
        }
        library = library.child(tabs);
        if self.source_kind.is_none() {
            return library.child(self.media_sources(cx)).into_any_element();
        }
        if self.source_kind == Some(ItemKind::Bible) {
            library = library
                .child(action_button(
                    "biblia-incluida",
                    bible::BUNDLED_BIBLE_NAME,
                    CARD,
                    TEXT,
                    cx.listener(|console, _: &MouseDownEvent, _, cx| {
                        console.open_bundled_bible(cx)
                    }),
                ))
                .child(action_button(
                    "abrir-biblia-local",
                    if self.bible_open_pending {
                        "Abriendo Biblia…"
                    } else {
                        "Abrir archivo bíblico"
                    },
                    CARD,
                    TEXT,
                    cx.listener(|console, _: &MouseDownEvent, _, cx| console.choose_bible(cx)),
                ));
        }
        if self.library.data_path().is_none() {
            let help = if self.source_kind == Some(ItemKind::Bible) {
                "También puedes vincular tus versiones de FreeShow."
            } else {
                "Vincula tus datos de FreeShow para ver tus presentaciones y proyectos."
            };
            return library
                .child(div().text_color(rgb(MUTED)).child(help))
                .child(self.link_library_button(cx))
                .into_any_element();
        }
        if self.source_kind == Some(ItemKind::Show) {
            library = library.child(self.search_bar(cx));
            if let Some(status) = &self.import_status {
                library = library.child(div().text_color(rgb(MUTED)).child(status.clone()));
            }
        }
        if self.source_kind == Some(ItemKind::Show) && self.library.loaded_show_id().is_some() {
            library = library.child(action_button(
                "editar-show",
                "Editar presentación",
                CARD,
                TEXT,
                cx.listener(|console, _: &MouseDownEvent, _, cx| console.open_editor(cx)),
            ));
        }
        if self.source_kind == Some(ItemKind::Show) && !self.projects.is_active() {
            let layouts = self.library.show_layout_choices();
            if layouts.len() > 1 {
                let mut choices = div().flex().flex_wrap().gap(px(12.));
                for (index, (id, name)) in layouts.into_iter().enumerate() {
                    let layout = id.to_owned();
                    choices = choices.child(action_button(
                        ("orden-previa", index),
                        name.to_owned(),
                        CARD,
                        TEXT,
                        cx.listener(move |console, _: &MouseDownEvent, window, cx| {
                            if let Some(piece) = console.library.playback_layout(&layout) {
                                console.state.install_preview(piece);
                                console.focus.focus(window);
                                console.wake_stage(cx);
                                cx.notify();
                            }
                        }),
                    ));
                }
                library = library.child(div().child("Orden de la previa").child(choices));
            }
        }
        if self.source_kind == Some(ItemKind::Bible) && self.library.loaded_bible().is_some() {
            library = library.child(action_button(
                "consulta-biblia",
                "Consultar Biblia",
                CARD,
                TEXT,
                cx.listener(|console, _: &MouseDownEvent, _, cx| console.open_scripture(cx)),
            ));
        }
        if self.source_kind == Some(ItemKind::Show)
            && let Some(panel) = self.project_panel(cx)
        {
            library = library.child(panel);
        }
        if let Some(banner) = self.banner(cx) {
            library = library.child(banner);
        }
        library
            .child(self.cards(cx))
            .child(self.link_library_button(cx))
            .into_any_element()
    }

    fn slide_cues(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let slot = self.state.preview_slot()?;
        let cues = self.state.preview_cues();
        (cues.len() > 1).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().text_color(rgb(MUTED)).child(format!(
                    "Diapositiva {} de {}",
                    slot.slide + 1,
                    cues.len()
                )))
                .child(div().flex().flex_wrap().gap(px(6.)).children(
                    cues.into_iter().enumerate().map(|(index, (group, text))| {
                        let selected = slot.slide == index;
                        let label = if text.is_empty() { group.clone() } else { text };
                        div()
                            .id(("diapositiva-previa", index))
                            .w(px(170.))
                            .p(px(9.))
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(if selected { PREVIEW } else { LINE }))
                            .bg(rgb(PANEL))
                            .cursor_pointer()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(MUTED))
                                    .truncate()
                                    .child(format!("{}  {}", index + 1, group)),
                            )
                            .child(div().truncate().child(label))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |console, event: &MouseDownEvent, window, cx| {
                                    console.state.select_preview_slide(index);
                                    if event.click_count >= 2 {
                                        console.on_take(window, cx);
                                    } else {
                                        console.focus.focus(window);
                                        console.wake_stage(cx);
                                    }
                                }),
                            )
                    }),
                ))
                .into_any_element()
        })
    }

    fn link_library_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = if self.folder_pending {
            "Abriendo datos de FreeShow…".to_owned()
        } else if self.library.data_path().is_some() {
            format!("Cambiar datos · {}", self.library.folder_label())
        } else {
            "Vincular datos de FreeShow".to_owned()
        };
        action_button(
            "abrir-carpeta",
            label,
            CARD,
            TEXT,
            cx.listener(|console, _: &MouseDownEvent, _, cx| console.choose_folder(cx)),
        )
    }

    fn banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let banner = self.library.banner();
        if banner.notices().is_empty() {
            return None;
        }
        let summary = if banner.expanded() {
            "Ocultar detalles de importación".to_owned()
        } else {
            format!("Ver detalles de importación · {}", banner.summary())
        };
        let accent = if banner.has_error() { PROGRAM } else { PREVIEW };
        let lines: Vec<String> = if banner.expanded() {
            banner
                .notices()
                .iter()
                .map(|notice| {
                    let path = &notice.path;
                    let message = &notice.message;
                    format!("{path} — {message}")
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut row = div()
            .id("avisos")
            .w_full()
            .max_h(px(120.))
            .overflow_y_scroll()
            .p(px(6.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .bg(rgb(PANEL))
            .rounded_md()
            .cursor_pointer()
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(accent))
                    .child(summary),
            );
        for (index, line) in lines.into_iter().enumerate() {
            row = row.child(
                div()
                    .id(("aviso", index))
                    .text_size(px(12.))
                    .text_color(rgb(TEXT))
                    .child(line),
            );
        }
        Some(
            row.on_mouse_down(
                MouseButton::Left,
                cx.listener(|console, _: &MouseDownEvent, window, cx| {
                    console.library.toggle_banner();
                    console.focus.focus(window);
                    console.wake_stage(cx);
                    cx.notify();
                }),
            )
            .into_any_element(),
        )
    }

    fn actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let row = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .justify_center()
            .gap(px(6.))
            .child(action_button(
                "mandar",
                "Enviar en vivo",
                PREVIEW,
                INK,
                cx.listener(|console, _: &MouseDownEvent, window, cx| {
                    console.on_take(window, cx);
                }),
            ))
            .when(
                !matches!(self.state.program_monitor(), Monitor::Black),
                |row| {
                    row.child(action_button(
                        "negro",
                        "Poner en negro",
                        CARD,
                        PROGRAM,
                        cx.listener(|console, _: &MouseDownEvent, window, cx| {
                            console.on_clear(window, cx);
                        }),
                    ))
                },
            );
        let mut row = row;
        row = row.child(action_button(
            "elegir-monitor",
            if self.choosing_display {
                "Cerrar panel"
            } else {
                "Pantallas"
            },
            CARD,
            TEXT,
            cx.listener(|console, _: &MouseDownEvent, _, cx| {
                console.choosing_display = !console.choosing_display;
                console.wake_stage(cx);
                cx.notify();
            }),
        ));
        row.into_any_element()
    }

    fn screen_settings(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut content = div().flex().flex_col().gap(px(8.));
        if self.choosing_display {
            let displays = cx.displays();
            let mut choices = div().flex().flex_wrap().gap(px(8.)).child(action_button(
                "proyectar",
                "Abrir ventana de salida",
                CARD,
                TEXT,
                cx.listener(|console, _: &MouseDownEvent, _, cx| {
                    console.open_output(false, None, cx)
                }),
            ));
            if !self.outputs.is_empty() {
                choices = choices.child(action_button(
                    "otra-proyeccion",
                    "Agregar otra salida",
                    CARD,
                    TEXT,
                    cx.listener(|console, _: &MouseDownEvent, _, cx| {
                        console.open_output(true, None, cx)
                    }),
                ));
                choices = choices.child(action_button(
                    "cerrar-salidas",
                    "Cerrar salidas",
                    CARD,
                    TEXT,
                    cx.listener(|console, _: &MouseDownEvent, _, cx| {
                        for output in console.outputs.drain(..) {
                            let _ = output
                                .window
                                .update(cx, |_, window, _| window.remove_window());
                        }
                        console.output_error = None;
                        console.wake_stage(cx);
                    }),
                ));
            }
            for (index, display) in displays.into_iter().enumerate() {
                let id = display.id();
                let bounds = display.bounds();
                let label = format!(
                    "Monitor {} · {} × {}",
                    index + 1,
                    bounds.size.width,
                    bounds.size.height
                );
                choices = choices.child(action_button(
                    ("pantalla-proyeccion", index),
                    label,
                    CARD,
                    TEXT,
                    cx.listener(move |console, _: &MouseDownEvent, _, cx| {
                        console.open_output(true, Some(id), cx);
                    }),
                ));
            }
            content = content.child(choices);
        }
        self.choosing_display.then(|| content.into_any_element())
    }

    fn search_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = if self.search_text.is_empty() {
            "Buscar por título o letra".to_owned()
        } else {
            self.search_text.clone()
        };
        let status = if self.search_pending {
            Some("Buscando…".to_owned())
        } else {
            self.search_result.as_ref().map(|result| match result {
                Ok(hits) if hits.is_empty() => "Sin presentaciones coincidentes".to_owned(),
                Ok(hits) => format!("{} coincidencias", hits.len()),
                Err(error) => format!("No se pudo buscar: {error}"),
            })
        };
        let search = div()
            .flex()
            .items_center()
            .gap(px(5.))
            .child(
                div()
                    .id("consulta-biblioteca")
                    .track_focus(&self.search_focus)
                    .tab_stop(true)
                    .flex_1()
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(LINE))
                    .focus(|style| style.border_color(rgb(PREVIEW)))
                    .bg(rgb(CARD))
                    .p(px(8.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|console, _: &MouseDownEvent, window, cx| {
                            console.search_focus.focus(window);
                            console.wake_stage(cx);
                        }),
                    )
                    .child(div().truncate().child(label)),
            )
            .child(action_button(
                "buscar-biblioteca",
                "Buscar",
                CARD,
                TEXT,
                cx.listener(|console, _: &MouseDownEvent, window, cx| {
                    console.search_focus.focus(window);
                    console.submit_search(cx);
                }),
            ));
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(5.))
            .child(search.w_full())
            .when_some(status, |panel, message| {
                panel.child(div().text_color(rgb(MUTED)).child(message))
            })
            .child(action_button(
                "importar-letra",
                "Importar letra",
                CARD,
                TEXT,
                cx.listener(|console, _: &MouseDownEvent, _, cx| console.import_song(cx)),
            ))
            .into_any_element()
    }

    fn cards(&self, cx: &mut Context<Self>) -> AnyElement {
        let cards: Vec<_> = self
            .library
            .cards()
            .iter()
            .enumerate()
            .filter(|(_, card)| self.source_kind.is_none_or(|kind| kind == card.kind))
            .filter(|(_, card)| match &self.search_result {
                Some(Ok(hits)) => {
                    card.kind == ItemKind::Show
                        && card.id.as_ref().is_some_and(|id| hits.contains(id))
                }
                _ => true,
            })
            .map(|(index, card)| {
                (
                    index,
                    card.name.clone(),
                    card.file_name.clone(),
                    crate::library::status_line(card),
                    status_color(&card.phase),
                    self.library.is_selected(index),
                    self.library.is_on_air(index),
                )
            })
            .collect();
        let empty = cards.is_empty();
        let cards = cards.into_iter().map(
            |(index, title, file_name, status, status_color, selected, on_air)| {
                self.card(
                    PaintedCard {
                        index,
                        title,
                        file_name,
                        status,
                        status_color,
                        selected,
                        on_air,
                    },
                    cx,
                )
            },
        );
        div()
            .id("fuentes")
            .flex_1()
            .overflow_y_scroll()
            .when(empty, |list| {
                list.child(div().text_color(rgb(MUTED)).child(
                    if self.library.data_path().is_some() {
                        "No hay fuentes en esta vista"
                    } else {
                        "Abre una carpeta de datos para cargar tus presentaciones y Biblias"
                    },
                ))
            })
            .child(div().flex().flex_col().gap(px(5.)).children(cards))
            .into_any_element()
    }

    fn card(&self, painted: PaintedCard, cx: &mut Context<Self>) -> AnyElement {
        let PaintedCard {
            index,
            title,
            file_name,
            status,
            status_color,
            selected,
            on_air,
        } = painted;
        let border = if selected { PREVIEW } else { LINE };
        let mut card = div()
            .id(("fuente", index))
            .w_full()
            .min_h(px(48.))
            .flex_shrink_0()
            .p(px(10.))
            .gap(px(3.))
            .flex()
            .flex_col()
            .justify_center()
            .rounded_md()
            .cursor_pointer()
            .bg(rgb(CARD))
            .border_2()
            .border_color(rgb(border))
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .truncate()
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .truncate()
                    .child(file_name),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(status_color))
                    .child(status),
            );
        if on_air {
            card = card.child(
                div()
                    .text_size(px(12.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(PROGRAM))
                    .child("AL AIRE"),
            );
        }
        card.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |console, event: &MouseDownEvent, window, cx| {
                console.on_card(index, event.click_count, window, cx);
            }),
        )
        .into_any_element()
    }
}

struct PaintedCard {
    index: usize,
    title: String,
    file_name: String,
    status: String,
    status_color: u32,
    selected: bool,
    on_air: bool,
}

fn status_color(phase: &Phase) -> u32 {
    match phase {
        Phase::Failed { .. } => PROGRAM,
        Phase::Loading => PREVIEW,
        Phase::Unloadable { .. } | Phase::Ready | Phase::Loaded => MUTED,
    }
}

fn action_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
    background: u32,
    foreground: u32,
    on_click: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .min_h(px(34.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .cursor_pointer()
        .bg(rgb(background))
        .border_2()
        .border_color(rgb(if background == CARD { LINE } else { background }))
        .text_size(px(14.))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(foreground))
        .child(label.into())
        .on_mouse_down(MouseButton::Left, on_click)
        .into_any_element()
}

fn monitor(
    content: &Monitor,
    video: &Entity<VideoSurface>,
    transport: Option<gpui::Div>,
) -> gpui::Div {
    let visual = if matches!(content, Monitor::Video(_) | Monitor::Document { .. }) {
        div()
            .id("video-previa")
            .group("video-previa")
            .size_full()
            .relative()
            .bg(rgb(CANVAS))
            .border_1()
            .border_color(rgb(PREVIEW))
            .rounded_md()
            .overflow_hidden()
            .child(div().absolute().inset_0().child(video.clone()))
            .children(transport)
            .into_any_element()
    } else {
        frame(PREVIEW, content).size_full().into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .gap(px(6.))
        .child(
            div()
                .text_size(px(15.))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(rgb(PREVIEW))
                .child("Previa"),
        )
        .child(widescreen(
            div()
                .relative()
                .child(div().absolute().inset_0().child(visual)),
        ))
}

fn program_monitor(picture: &Picture, video: &Entity<VideoSurface>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .gap(px(6.))
        .child(
            div()
                .text_size(px(16.))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(rgb(PROGRAM))
                .child("Programa"),
        )
        .child(widescreen(program_frame(picture, video)))
        .into_any_element()
}

fn program_frame(picture: &Picture, video: &Entity<VideoSurface>) -> gpui::Div {
    let mut frame = div()
        .relative()
        .w_full()
        .bg(rgb(CANVAS))
        .border_2()
        .border_color(rgb(PROGRAM))
        .rounded_md()
        .overflow_hidden();
    for layer in &picture.layers {
        frame = frame.child(
            if matches!(&layer.monitor, Monitor::Video(_) | Monitor::Document { .. }) {
                div()
                    .absolute()
                    .inset_0()
                    .opacity(layer.opacity)
                    .child(video.clone())
                    .into_any_element()
            } else {
                program_layer(layer)
            },
        );
    }
    frame
}

fn program_layer(layer: &Layer) -> AnyElement {
    let fill = match &layer.monitor {
        Monitor::Black => 0,
        Monitor::Image(_) | Monitor::Video(_) | Monitor::Audio(_) | Monitor::Document { .. } => {
            CANVAS
        }
        Monitor::Empty | Monitor::Slide { .. } => PANEL,
    };
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .opacity(layer.opacity)
        .bg(rgb(fill))
        .p(px(24.))
        .child(frame_body(&layer.monitor))
        .into_any_element()
}

fn widescreen(mut frame: gpui::Div) -> gpui::Div {
    // El alto mínimo tiene que poder achicarse: en un escritorio de 1024 px
    // dos cuadros 16:9 más la columna de audio no entran si el piso es 220.
    frame.style().aspect_ratio = Some(16.0 / 9.0);
    frame.w_full().min_h(px(128.))
}

fn frame(accent: u32, content: &Monitor) -> gpui::Div {
    let fill = match content {
        Monitor::Black
        | Monitor::Image(_)
        | Monitor::Video(_)
        | Monitor::Audio(_)
        | Monitor::Document { .. } => CANVAS,
        Monitor::Empty | Monitor::Slide { .. } => PANEL,
    };
    div()
        .w_full()
        .bg(rgb(fill))
        .border_2()
        .border_color(rgb(accent))
        .rounded_md()
        .overflow_hidden()
        .p(px(24.))
        .child(frame_body(content))
}

fn projected_image(path: &std::path::Path) -> gpui::Img {
    gpui::img(path)
        .size_full()
        .object_fit(gpui::ObjectFit::Contain)
}

fn frame_body(content: &Monitor) -> AnyElement {
    match content {
        Monitor::Image(path) => projected_image(path).into_any_element(),
        Monitor::Audio(path) => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(format!(
                "Audio · {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ))
            .into_any_element(),
        Monitor::Video(path) => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(format!(
                "Video · {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ))
            .into_any_element(),
        Monitor::Empty => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .text_size(px(28.))
                    .text_color(rgb(MUTED))
                    .child("Elegí una fuente"),
            )
            .into_any_element(),
        Monitor::Black | Monitor::Document { .. } => {
            div().size_full().bg(rgb(0)).into_any_element()
        }
        Monitor::Slide {
            title,
            group,
            lines,
            index,
            count,
        } => {
            let mut text = div().flex().flex_col().gap(px(8.)).child(
                div()
                    .text_size(px(30.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(title.clone()),
            );
            if !group.is_empty() {
                text = text.child(
                    div()
                        .text_size(px(18.))
                        .text_color(rgb(MUTED))
                        .child(group.clone()),
                );
            }
            for line in lines {
                text = text.child(div().text_size(px(26.)).child(line.clone()));
            }
            let position = if *count == 0 {
                String::new()
            } else {
                format!("{} / {}", index + 1, count)
            };
            div()
                .size_full()
                .flex()
                .flex_col()
                .justify_between()
                .gap(px(12.))
                .child(text)
                .child(
                    div()
                        .text_size(px(18.))
                        .text_color(rgb(MUTED))
                        .child(position),
                )
                .into_any_element()
        }
    }
}

impl Console {
    fn fader_row(&self, view: Entity<Console>, cx: &mut Context<Self>) -> AnyElement {
        let channels: Vec<_> = self
            .state
            .mixer()
            .channels()
            .iter()
            .enumerate()
            .take(1)
            .map(|(index, channel)| {
                (
                    index,
                    channel.name(),
                    channel.level(),
                    channel.is_muted(),
                    format_db(channel.level()),
                )
            })
            .collect();
        let faders = channels.into_iter().map(|(index, name, level, muted, db)| {
            fader(index, name, level, muted, db, view.clone(), cx)
        });
        div()
            .flex()
            .flex_row()
            .items_end()
            .gap(px(12.))
            .size_full()
            .children(faders)
            .into_any_element()
    }

    fn audio_column(&self) -> AnyElement {
        let faders = AnyView::from(self.faders.clone()).cached(fader_cache_style());
        div()
            .id("audio")
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.))
            .p(px(10.))
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(LINE))
            .rounded_md()
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child("Audio"),
            )
            .child(faders)
            .child(self.meter.clone())
            .into_any_element()
    }
}

fn fader(
    index: usize,
    name: &'static str,
    level: f32,
    muted: bool,
    db: String,
    view: Entity<Console>,
    cx: &mut Context<Console>,
) -> AnyElement {
    let color = if muted { MUTED } else { PREVIEW };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(6.))
        .flex_1()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(14.))
                        .child(format!("{name} · {db}")),
                )
                .child(mute_button(index, muted, cx)),
        )
        .child(fader_track(index, level, color, view))
        .into_any_element()
}

fn fader_track(index: usize, level: f32, color: u32, view: Entity<Console>) -> AnyElement {
    let clamped = level.clamp(0.0, 1.0);
    div()
        .relative()
        .w(px(22.))
        .h(px(TRACK))
        .child(
            div()
                .size_full()
                .bg(rgb(CANVAS))
                .rounded_md()
                .flex()
                .flex_col()
                .justify_end()
                .child(div().w_full().h(px(TRACK * clamped)).bg(rgb(color))),
        )
        .child(
            // on_mouse_event solo vale en paint. En prepaint GPUI aborta.
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    watch_fader(index, bounds, view, window);
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .into_any_element()
}

fn watch_fader(index: usize, bounds: Bounds<Pixels>, view: Entity<Console>, window: &mut Window) {
    window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
        if phase.bubble() && event.button == MouseButton::Left && bounds.contains(&event.position) {
            view.update(cx, |console, cx| {
                console.grab = Some((index, bounds));
                console.drag_fader(index, &bounds, event.position);
                console.wake_faders(cx);
            });
        }
    });
}

fn mute_button(index: usize, muted: bool, cx: &mut Context<Console>) -> AnyElement {
    let label = if muted { "Activar" } else { "Silenciar" };
    let color = if muted { PROGRAM } else { TEXT };
    div()
        .id(("mute", index))
        .min_h(px(26.))
        .w_full()
        .px(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .cursor_pointer()
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(color))
        .text_size(px(12.))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(color))
        .child(label)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |console, _: &MouseDownEvent, window, cx| {
                console.state.toggle_mute(index);
                console.focus.focus(window);
                console.wake_faders(cx);
                cx.notify();
            }),
        )
        .into_any_element()
}

fn meter(bars_px: [i32; 2]) -> AnyElement {
    let hot = (METER_BAR_PX * 0.75).round() as i32;
    let bars = bars_px.into_iter().map(|height| {
        let color = if height > hot { PROGRAM } else { PREVIEW };
        div()
            .w(px(5.))
            .h(px(TRACK))
            .bg(rgb(CANVAS))
            .rounded_md()
            .flex()
            .flex_col()
            .justify_end()
            .child(
                div()
                    .w_full()
                    .h(px(TRACK * height.max(0) as f32 / METER_BAR_PX))
                    .bg(rgb(color)),
            )
    });
    div()
        .flex()
        .items_end()
        .gap(px(3.))
        .children(bars)
        .into_any_element()
}

fn header_cache_style() -> StyleRefinement {
    StyleRefinement::default().h(px(56.)).flex_shrink_0()
}

fn stage_cache_style() -> StyleRefinement {
    StyleRefinement::default().flex_1().min_w(px(0.))
}

fn fader_cache_style() -> StyleRefinement {
    StyleRefinement::default().flex_1().h(px(FADER_COL_H))
}

impl Vu {
    fn new(gain: ih_media::TrackGain) -> Self {
        Self {
            gain,
            active: false,
            ticking: false,
            shown: [0, 0],
        }
    }

    fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if self.active && !active {
            self.active = false;
            self.paint_if_moved(cx);
        } else if active {
            self.active = true;
            self.ensure_tick(cx);
        }
    }

    fn paint_if_moved(&mut self, cx: &mut Context<Self>) {
        let peaks = self.gain.take_peaks();
        let levels = if self.active { peaks } else { [0.0; 2] };
        let next = levels.map(meter_bar_px);
        if meter_bars_moved(self.shown, next) {
            self.shown = next;
            cx.notify();
        }
    }

    fn ensure_tick(&mut self, cx: &mut Context<Self>) {
        if self.ticking {
            return;
        }
        self.ticking = true;
        cx.spawn(async move |vu, cx| {
            loop {
                cx.background_executor().timer(METER_TICK).await;
                let keep = vu
                    .update(cx, |vu, cx| {
                        if !vu.active {
                            vu.ticking = false;
                        }
                        vu.paint_if_moved(cx);
                        vu.ticking
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }
}

impl Render for Faders {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        note_frame(b'A');
        let Some(view) = self.console.upgrade() else {
            return div().into_any_element();
        };
        let handle = view.clone();
        view.update(cx, |console, cx| console.fader_row(handle, cx))
    }
}

impl Render for Board {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        note_frame(b'B');
        self.console
            .update(cx, |console, cx| console.stage(console.elapsed(), cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}

impl Render for Sources {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.console
            .update(cx, |console, cx| console.sources(cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}

impl Render for Vu {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        meter(self.shown)
    }
}

#[cfg(test)]
mod tests {
    use super::{frame_trace_enabled, write_frame};

    #[test]
    fn sin_la_variable_no_se_escribe_nada() {
        let mut buf = Vec::new();
        write_frame(frame_trace_enabled(None), b'F', &mut buf);
        write_frame(frame_trace_enabled(Some("")), b'F', &mut buf);
        write_frame(frame_trace_enabled(Some("0")), b'F', &mut buf);
        write_frame(frame_trace_enabled(Some("true")), b'F', &mut buf);
        assert!(buf.is_empty(), "sin IH_FRAME_TRACE=1 no se escribe");
        write_frame(frame_trace_enabled(Some("1")), b'F', &mut buf);
        assert_eq!(buf, b"F\n");
    }
}
