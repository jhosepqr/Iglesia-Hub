//! Ventana GPUI. Cada cuadro toma el frame más nuevo del buzón y, si
//! cambió la generación, lo sube con `paint_image`. El frame anterior
//! sale del atlas con `drop_image`.
//!
//! `draw_surfaces` no entra en este camino: en este pin, en Windows,
//! no dibuja nada.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{
    App, Application, Bounds, Corners, Pixels, RenderImage, TitlebarOptions, Window, WindowBounds,
    WindowOptions, canvas, div, point, prelude::*, px, rgb, size,
};
use image::{Frame, ImageBuffer, Rgba};
use smallvec::SmallVec;

use crate::clip::{ClipSpec, DecodeStats, OPENH264_VERSION, spawn_decoder};
use crate::frame::VideoFrame;
use crate::mailbox::{ArcSwapMailbox, FrameMailbox};
use crate::options::Options;
use crate::ram::rss_bytes;
use crate::report::{DRAW_SURFACES_NOTE, DropRam, GPUI_REV, RamSample, SpikeReport, write_json};

const CANVAS: u32 = 0x12141a;
const PANEL: u32 = 0x1c1f27;
const TEXT: u32 = 0xf2f3f5;
const MUTED: u32 = 0xa8aeb8;

/// El título que busca la captura de CI. Tiene que coincidir con `IhVideoShot.cs`.
pub const WINDOW_TITLE: &str = "Iglesia Hub video";

const STARTUP_LIMIT: Duration = Duration::from_secs(300);

struct Shown {
    generation: u64,
    image: Arc<RenderImage>,
}

struct PaintJob {
    image: Arc<RenderImage>,
    generation: u64,
    width: u32,
    height: u32,
    fresh: bool,
}

struct UploadNote {
    us: u64,
    generation: u64,
    width: u32,
    height: u32,
    image: Arc<RenderImage>,
    error: Option<String>,
}

pub struct Player {
    mailbox: Arc<ArcSwapMailbox>,
    stats: Arc<DecodeStats>,
    stop: Arc<AtomicBool>,
    uploads: Arc<Mutex<Option<UploadNote>>>,
    options: Options,
    ram_start: Option<u64>,
    ram_first: Option<u64>,
    ram_por_segundo: Vec<RamSample>,
    next_ram_at: Option<Instant>,
    opened: Instant,
    measure_start: Option<Instant>,
    report_at: Option<Instant>,
    closing: bool,
    shown: Option<Shown>,
    upload_us: Vec<u64>,
    prepare_us: Vec<u64>,
    upload_errors: u64,
    first_upload_error: Option<String>,
    drop_errors: u64,
    first_drop_error: Option<String>,
    images_released: u64,
    primer_drop: Option<DropRam>,
    ultimo_drop: Option<DropRam>,
    presented: u64,
    upload_factor: u32,
    uploaded_width: u32,
    uploaded_height: u32,
    notas: Vec<String>,
}

pub fn run(options: Options) -> Result<(), String> {
    install_panic_hook();
    let ram_start = rss_bytes();
    let mailbox = Arc::new(ArcSwapMailbox::new());
    let stop = Arc::new(AtomicBool::new(false));
    let stats = Arc::new(DecodeStats::new());
    let uploads = Arc::new(Mutex::new(None));
    // `clone` se resuelve sobre `Arc<ArcSwapMailbox>` y después se achica al trait.
    // `Arc::clone(&mailbox)` con el tipo de destino puesto al revés no compila.
    let mailbox_for_decoder: Arc<dyn FrameMailbox> = mailbox.clone();
    let stop_for_player = Arc::clone(&stop);
    let worker = spawn_decoder(
        mailbox_for_decoder,
        ClipSpec {
            width: options.width,
            height: options.height,
            frames: options.clip_frames,
            fps: options.fps,
        },
        options.pace,
        Arc::clone(&stop),
        Arc::clone(&stats),
    );

    let window = options.clone();
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(
                px(f32::from(
                    u16::try_from(window.window_width).unwrap_or(u16::MAX),
                )),
                px(f32::from(
                    u16::try_from(window.window_height).unwrap_or(u16::MAX),
                )),
            ),
        };
        let player = Player {
            mailbox,
            stats,
            stop: stop_for_player,
            uploads,
            options: window,
            ram_start,
            ram_first: None,
            ram_por_segundo: Vec::new(),
            next_ram_at: None,
            opened: Instant::now(),
            measure_start: None,
            report_at: None,
            closing: false,
            shown: None,
            upload_us: Vec::new(),
            prepare_us: Vec::new(),
            upload_errors: 0,
            first_upload_error: None,
            drop_errors: 0,
            first_drop_error: None,
            images_released: 0,
            primer_drop: None,
            ultimo_drop: None,
            presented: 0,
            upload_factor: 1,
            uploaded_width: 0,
            uploaded_height: 0,
            notas: vec![DRAW_SURFACES_NOTE.to_string()],
        };
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(WINDOW_TITLE.into()),
                    ..TitlebarOptions::default()
                }),
                ..WindowOptions::default()
            },
            move |_, cx| cx.new(|_| player),
        )
        .expect("abrir la ventana de video");
        cx.activate(true);
    });
    // Si la ventana se cerró antes del reporte, el hilo todavía está en el bucle.
    stop.store(true, Ordering::Release);
    let _ = worker.join();
    Ok(())
}

fn install_panic_hook() {
    let path = std::env::temp_dir().join("ih-video-spike-panic.log");
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let line = format!("{info}\n");
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = file.write_all(line.as_bytes());
        }
        eprintln!("ih-video-spike: {info}");
        previous(info);
    }));
}

impl Player {
    fn harvest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = {
            let mut guard = self
                .uploads
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.take()
        };
        let Some(note) = note else {
            return;
        };
        if let Some(error) = note.error {
            self.upload_errors += 1;
            if self.first_upload_error.is_none() {
                self.first_upload_error = Some(error.clone());
            }
            if self.upload_factor < 4 && error.to_ascii_lowercase().contains("allocat") {
                self.upload_factor *= 2;
                self.notas.push(format!(
                    "la subida de {}x{} falló ({error}). El siguiente frame va con factor {}.",
                    note.width, note.height, self.upload_factor
                ));
            }
            return;
        }

        self.upload_us.push(note.us);
        if let Some(previous) = self.shown.replace(Shown {
            generation: note.generation,
            image: note.image,
        }) {
            // `App::drop_image` es lo que `cx` expone. Durante el render la
            // ventana no está en `App.windows`, así que hay que pasarla.
            // En este pin `Window::drop_image` siempre vuelve `Ok(())`:
            // saca el tile y, si la textura queda sin usos, la deja en la
            // free-list. No llama a Release.
            let antes = rss_bytes();
            cx.drop_image(previous.image, Some(window));
            let despues = rss_bytes();
            self.images_released += 1;
            if let (Some(antes), Some(despues)) = (antes, despues) {
                let sample = DropRam { antes, despues };
                if self.primer_drop.is_none() {
                    self.primer_drop = Some(sample.clone());
                }
                self.ultimo_drop = Some(sample);
            }
        }
        self.uploaded_width = note.width;
        self.uploaded_height = note.height;
        if self.measure_start.is_none() {
            let now = Instant::now();
            self.measure_start = Some(now);
            self.ram_first = rss_bytes();
            self.push_ram_sample(0.0);
            self.next_ram_at = Some(now + Duration::from_secs(1));
        }
        self.presented += 1;
    }

    fn sample_ram(&mut self) {
        let Some(start) = self.measure_start else {
            return;
        };
        let Some(next) = self.next_ram_at else {
            return;
        };
        if Instant::now() < next {
            return;
        }
        self.push_ram_sample(start.elapsed().as_secs_f64());
        self.next_ram_at = Some(Instant::now() + Duration::from_secs(1));
    }

    fn push_ram_sample(&mut self, t_s: f64) {
        let Some(bytes) = rss_bytes() else {
            return;
        };
        self.ram_por_segundo.push(RamSample { t_s, bytes });
    }

    fn poll_clock(&mut self, cx: &mut Context<Self>) {
        if let Some(wrote) = self.report_at {
            if wrote.elapsed() >= Duration::from_secs(self.options.hold_secs) {
                cx.quit();
            }
            return;
        }
        if self.closing {
            self.write_report();
            return;
        }
        self.sample_ram();
        if self.measure_start.is_none() && self.opened.elapsed() >= STARTUP_LIMIT {
            self.notas.push(
                "no se presentó ningún frame antes del tope de arranque (300 s).".to_string(),
            );
            self.closing = true;
            return;
        }
        if self
            .measure_start
            .is_some_and(|start| start.elapsed() >= Duration::from_secs(self.options.seconds))
        {
            self.closing = true;
        }
    }

    fn prepare_job(&mut self) -> Option<PaintJob> {
        let latest = self.mailbox.latest()?;
        if self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.generation == latest.generation)
        {
            let shown = self.shown.as_ref()?;
            return Some(PaintJob {
                image: Arc::clone(&shown.image),
                generation: shown.generation,
                width: self.uploaded_width,
                height: self.uploaded_height,
                fresh: false,
            });
        }

        let (width, height, pixels) = scaled(&latest, self.upload_factor);
        let started = Instant::now();
        match render_image(pixels, width, height) {
            Ok(image) => {
                self.prepare_us.push(as_micros(started.elapsed()));
                Some(PaintJob {
                    image,
                    generation: latest.generation,
                    width,
                    height,
                    fresh: true,
                })
            }
            Err(error) => {
                self.upload_errors += 1;
                if self.first_upload_error.is_none() {
                    self.first_upload_error = Some(error);
                }
                let shown = self.shown.as_ref()?;
                Some(PaintJob {
                    image: Arc::clone(&shown.image),
                    generation: shown.generation,
                    width: self.uploaded_width,
                    height: self.uploaded_height,
                    fresh: false,
                })
            }
        }
    }

    fn write_report(&mut self) {
        if self.report_at.is_some() {
            return;
        }
        self.stop.store(true, Ordering::Release);
        let measured = self
            .measure_start
            .map(|start| start.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        let last_t = self.ram_por_segundo.last().map(|sample| sample.t_s);
        if self.measure_start.is_some() && last_t.is_none_or(|t_s| measured - t_s > 0.2) {
            self.push_ram_sample(measured);
        }
        let fps = (measured > 0.0).then_some(self.presented as f64 / measured);
        let account = self.mailbox.accounting();
        let mut notas = self.notas.clone();
        if let Some(error) = &self.first_drop_error {
            notas.push(format!("drop_image falló: {error}"));
        }
        if self.upload_factor != 1 {
            notas.push(format!(
                "el atlas no aceptó el frame completo. La medición de upload es con factor {}.",
                self.upload_factor
            ));
        }
        let mut report = SpikeReport {
            modo: "ventana".to_string(),
            pin_gpui: GPUI_REV.to_string(),
            decoder: format!("openh264 {OPENH264_VERSION}, feature source"),
            licencia_decoder: "BSD-2-Clause (Cisco el núcleo, Ralf Biedert el wrapper)".to_string(),
            ancho: u32::try_from(self.stats.width.load(Ordering::Relaxed))
                .unwrap_or(self.options.width),
            alto: u32::try_from(self.stats.height.load(Ordering::Relaxed))
                .unwrap_or(self.options.height),
            subida_ancho: self.uploaded_width,
            subida_alto: self.uploaded_height,
            fps_pedido: self.options.fps,
            segundos_pedidos: self.options.seconds,
            segundos: measured,
            factor_de_subida: self.upload_factor,
            errores_de_decode: self.stats.decode_errors.load(Ordering::Relaxed),
            decodificados: self.stats.decoded.load(Ordering::Relaxed),
            publicados: account.published,
            descartados: account.dropped,
            tomados: account.claimed,
            presentados: self.presented,
            fps,
            upload_p50_us: None,
            upload_p95_us: None,
            prepare_p50_us: None,
            prepare_p95_us: None,
            muestras_upload: 0,
            errores_de_subida: self.upload_errors,
            primer_error_de_subida: self.first_upload_error.clone(),
            imagenes_liberadas: self.images_released,
            errores_de_drop: self.drop_errors,
            primer_drop: self.primer_drop.clone(),
            ultimo_drop: self.ultimo_drop.clone(),
            ram_inicio_bytes: self.ram_start,
            ram_primer_frame_bytes: self.ram_first,
            ram_fin_bytes: rss_bytes(),
            encode_ms: self.stats.encode_ms.load(Ordering::Relaxed),
            clip_bytes: self.stats.clip_bytes.load(Ordering::Relaxed),
            clip_frames: self.options.clip_frames,
            con_pace: self.options.pace,
            ruta: "Window::paint_image → atlas D3D11 (get_or_insert_with). No draw_surfaces."
                .to_string(),
            error_decoder: self.stats.error_message(),
            notas,
            ram_por_segundo: self.ram_por_segundo.clone(),
            resumen: String::new(),
        };
        report.fill_percentiles(&mut self.upload_us, &mut self.prepare_us);
        report.write_resumen();
        eprintln!("ih-video-spike: {}", report.resumen);
        if let Err(error) = write_json(&self.options.report, &report) {
            eprintln!("ih-video-spike: {error}");
            self.notas.push(error);
        }
        self.report_at = Some(Instant::now());
    }

    fn status_line(&self) -> String {
        let account = self.mailbox.accounting();
        if self.presented == 0 {
            if let Some(error) = self.stats.error_message() {
                return format!("Sin video. {error}");
            }
            if let Some(error) = &self.first_upload_error {
                return format!("Sin subir el frame. {error}");
            }
            return format!(
                "Codificando clip {}x{}…  pin 69e2130",
                self.options.width, self.options.height
            );
        }
        let generation = self
            .shown
            .as_ref()
            .map(|shown| shown.generation)
            .unwrap_or(0);
        format!(
            "gen {generation}  ·  presentados {}  ·  descartados {}  ·  {}x{}  ·  pin 69e2130",
            self.presented, account.dropped, self.uploaded_width, self.uploaded_height
        )
    }
}

impl Render for Player {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.request_animation_frame();
        self.harvest(window, cx);
        self.poll_clock(cx);
        let job = self.prepare_job();
        let video_w = job.as_ref().map(|job| job.width).unwrap_or(16);
        let video_h = job.as_ref().map(|job| job.height).unwrap_or(9);
        let log = Arc::clone(&self.uploads);
        let status = self.status_line();

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(CANVAS))
            .text_color(rgb(TEXT))
            .text_size(px(18.0))
            .child(
                div().flex_1().w_full().child(
                    canvas(
                        move |_bounds, _window, _cx| job,
                        move |bounds, job, window, _cx| {
                            paint_frame(bounds, job, window, &log, video_w, video_h);
                        },
                    )
                    .size_full(),
                ),
            )
            .child(status_bar(status))
    }
}

fn paint_frame(
    bounds: Bounds<Pixels>,
    job: Option<PaintJob>,
    window: &mut Window,
    log: &Mutex<Option<UploadNote>>,
    video_w: u32,
    video_h: u32,
) {
    let Some(job) = job else {
        return;
    };
    let started = Instant::now();
    let painted = window.paint_image(
        letterbox(bounds, video_w, video_h),
        Corners::default(),
        Arc::clone(&job.image),
        0,
        false,
    );
    if !job.fresh {
        return;
    }
    let note = UploadNote {
        us: as_micros(started.elapsed()),
        generation: job.generation,
        width: job.width,
        height: job.height,
        image: job.image,
        error: painted.err().map(|error| error.to_string()),
    };
    *log.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(note);
}

fn status_bar(status: String) -> impl IntoElement {
    div()
        .h(px(56.0))
        .w_full()
        .flex()
        .items_center()
        .px(px(16.0))
        .bg(rgb(PANEL))
        .text_color(rgb(MUTED))
        .child(status)
}

fn letterbox(bounds: Bounds<Pixels>, width: u32, height: u32) -> Bounds<Pixels> {
    // `Pixels` no expone el f32. Dividir por 1 px da el número.
    let view_w = bounds.size.width / px(1.0);
    let view_h = bounds.size.height / px(1.0);
    if view_w <= 0.0 || view_h <= 0.0 || width == 0 || height == 0 {
        return bounds;
    }
    let video = width as f32 / height as f32;
    let view = view_w / view_h;
    if view > video {
        let fitted = view_h * video;
        let x = bounds.origin.x + px((view_w - fitted) / 2.0);
        Bounds {
            origin: point(x, bounds.origin.y),
            size: size(px(fitted), px(view_h)),
        }
    } else {
        let fitted = view_w / video;
        let y = bounds.origin.y + px((view_h - fitted) / 2.0);
        Bounds {
            origin: point(bounds.origin.x, y),
            size: size(px(view_w), px(fitted)),
        }
    }
}

fn scaled(frame: &VideoFrame, factor: u32) -> (u32, u32, Vec<u8>) {
    let factor = factor.max(1);
    if factor == 1 {
        return (frame.width, frame.height, frame.take_bytes());
    }
    let width = frame.width / factor;
    let height = frame.height / factor;
    if width == 0 || height == 0 {
        return (frame.width, frame.height, frame.take_bytes());
    }
    frame.with_bytes(|bgra| {
        let mut out = Vec::with_capacity(width as usize * height as usize * 4);
        for y in 0..height {
            for x in 0..width {
                let src = ((y * factor * frame.width + x * factor) * 4) as usize;
                let end = src + 4;
                if end <= bgra.len() {
                    out.extend_from_slice(&bgra[src..end]);
                }
            }
        }
        (width, height, out)
    })
}

fn render_image(bgra: Vec<u8>, width: u32, height: u32) -> Result<Arc<RenderImage>, String> {
    let expected = width as usize * height as usize * 4;
    if bgra.len() != expected {
        return Err(format!(
            "bgra de {} bytes, se esperaban {expected}",
            bgra.len()
        ));
    }
    let buffer = ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(width, height, bgra)
        .ok_or_else(|| "ImageBuffer rechazó el frame".to_string())?;
    let frame = Frame::new(buffer);
    let mut frames = SmallVec::<[Frame; 1]>::new();
    frames.push(frame);
    Ok(Arc::new(RenderImage::new(frames)))
}

fn as_micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}
