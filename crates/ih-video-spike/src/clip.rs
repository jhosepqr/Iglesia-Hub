//! Clip sintético. Lo genera el propio spike con OpenH264, así que no
//! entra un archivo de video al repo.
//!
//! OpenH264 (Cisco) es BSD-2-Clause. El crate `openh264` 0.9.10 también,
//! y con la feature `source` compila la biblioteca desde el código que
//! trae el crate. En `windows-latest` no hay que instalar ffmpeg ni el
//! binario de Cisco.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use openh264::decoder::Decoder;
use openh264::encoder::{
    BitRate, Complexity, Encoder, EncoderConfig, FrameRate, IntraFramePeriod, Level,
    RateControlMode, UsageType,
};
use openh264::formats::{RgbSliceU8, YUVBuffer, YUVSource};
use openh264::{OpenH264API, nal_units};

use crate::frame::VideoFrame;
use crate::mailbox::FrameMailbox;

pub const OPENH264_VERSION: &str = "0.9.10";

/// Qué clip armar.
#[derive(Debug, Clone, Copy)]
pub struct ClipSpec {
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: u32,
}

/// Bitstream Annex B y los datos que el JSON necesita.
#[derive(Debug, Clone)]
pub struct EncodedClip {
    pub annex_b: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: u32,
    pub encode_ms: u64,
}

/// Contadores que el hilo decoder actualiza y la ventana lee.
#[derive(Debug)]
pub struct DecodeStats {
    pub encode_ms: AtomicU64,
    pub decoded: AtomicU64,
    pub decode_errors: AtomicU64,
    pub clip_bytes: AtomicU64,
    pub width: AtomicU64,
    pub height: AtomicU64,
    pub error: Mutex<Option<String>>,
}

impl DecodeStats {
    pub fn new() -> Self {
        Self {
            encode_ms: AtomicU64::new(0),
            decoded: AtomicU64::new(0),
            decode_errors: AtomicU64::new(0),
            clip_bytes: AtomicU64::new(0),
            width: AtomicU64::new(0),
            height: AtomicU64::new(0),
            error: Mutex::new(None),
        }
    }

    pub fn note_error(&self, message: String) {
        let mut guard = self
            .error
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.is_none() {
            *guard = Some(message);
        }
    }

    pub fn error_message(&self) -> Option<String> {
        self.error
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }
}

impl Default for DecodeStats {
    fn default() -> Self {
        Self::new()
    }
}

const BARS: [[u8; 3]; 6] = [
    [220, 40, 40],
    [230, 180, 40],
    [40, 170, 70],
    [40, 90, 210],
    [200, 60, 160],
    [235, 235, 235],
];

/// Ancho y alto múltiplos de 8, que es lo que el SIMD de OpenH264 pide.
pub fn align_dimension(value: u32) -> u32 {
    value.max(16) & !7
}

pub fn encode_clip(spec: &ClipSpec) -> Result<EncodedClip, String> {
    let width = align_dimension(spec.width);
    let height = align_dimension(spec.height);
    let frames = spec.frames.max(1);
    let fps = spec.fps.max(1);
    let started = Instant::now();

    let api = OpenH264API::from_source();
    let mut config = EncoderConfig::new()
        .bitrate(BitRate::from_bps(4_000_000))
        .max_frame_rate(FrameRate::from_hz(fps as f32))
        .rate_control_mode(RateControlMode::Bitrate)
        .complexity(Complexity::Low)
        .skip_frames(false)
        .num_threads(1)
        .usage_type(UsageType::ScreenContentRealTime)
        .intra_frame_period(IntraFramePeriod::from_num_frames(frames));
    if width >= 1280 {
        config = config.level(Level::Level_4_0);
    }
    let mut encoder = Encoder::with_api_config(api, config)
        .map_err(|error| format!("no pude abrir el encoder OpenH264: {error}"))?;

    let mut rgb = vec![0u8; width as usize * height as usize * 3];
    let mut annex_b = Vec::new();
    for index in 0..frames {
        fill_bars(&mut rgb, width, height, index);
        let source = RgbSliceU8::new(&rgb, (width as usize, height as usize));
        let yuv = YUVBuffer::from_rgb_source(source);
        let bitstream = encoder
            .encode(&yuv)
            .map_err(|error| format!("falló el frame {index} al codificar: {error}"))?;
        annex_b.extend_from_slice(&bitstream.to_vec());
    }

    if annex_b.is_empty() {
        return Err("OpenH264 no escribió ningún byte".to_string());
    }

    Ok(EncodedClip {
        annex_b,
        width,
        height,
        frames,
        fps,
        encode_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}

/// Decodifica el clip una vez, en orden. Lo usan el self-test y los tests.
pub fn decode_clip(clip: &EncodedClip) -> Result<Vec<VideoFrame>, String> {
    let mut decoder =
        Decoder::new().map_err(|error| format!("no pude abrir el decoder: {error}"))?;
    let mut frames = Vec::new();
    push_packets(&mut decoder, &clip.annex_b, &mut frames)?;
    Ok(frames)
}

fn push_packets(
    decoder: &mut Decoder,
    annex_b: &[u8],
    frames: &mut Vec<VideoFrame>,
) -> Result<(), String> {
    for packet in nal_units(annex_b) {
        match decoder.decode(packet) {
            Ok(Some(yuv)) => frames.push(owned_frame(&yuv, frames.len())?),
            Ok(None) => {}
            Err(error) => return Err(format!("decode: {error}")),
        }
    }
    let flushed = decoder
        .flush_remaining()
        .map_err(|error| format!("flush: {error}"))?;
    for yuv in &flushed {
        frames.push(owned_frame(yuv, frames.len())?);
    }
    Ok(())
}

fn owned_frame(
    yuv: &openh264::decoder::DecodedYUV<'_>,
    index: usize,
) -> Result<VideoFrame, String> {
    let (width, height) = YUVSource::dimensions(yuv);
    let width = u32::try_from(width).map_err(|_| "ancho fuera de rango".to_string())?;
    let height = u32::try_from(height).map_err(|_| "alto fuera de rango".to_string())?;
    let mut rgba = vec![0u8; YUVSource::rgba8_len(yuv)];
    yuv.write_rgba8(&mut rgba);
    // OpenH264 escribe R, G, B, A. GPUI guarda B, G, R, A.
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    let generation = u64::try_from(index).unwrap_or(u64::MAX).saturating_add(1);
    Ok(VideoFrame::new(generation, 0, width, height, rgba))
}

/// Arranca el hilo. Publica en el buzón hasta que `stop` pasa a verdadero.
/// El clip se recorre en bucle, a `fps`, para cubrir la ventana de medición.
pub fn spawn_decoder(
    mailbox: Arc<dyn FrameMailbox>,
    spec: ClipSpec,
    pace: bool,
    stop: Arc<AtomicBool>,
    stats: Arc<DecodeStats>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let clip = match encode_clip(&spec) {
            Ok(clip) => clip,
            Err(error) => {
                stats.note_error(error);
                return;
            }
        };
        stats.encode_ms.store(clip.encode_ms, Ordering::Relaxed);
        stats.clip_bytes.store(
            u64::try_from(clip.annex_b.len()).unwrap_or(u64::MAX),
            Ordering::Relaxed,
        );
        stats.width.store(u64::from(clip.width), Ordering::Relaxed);
        stats
            .height
            .store(u64::from(clip.height), Ordering::Relaxed);

        let mut play = Playback {
            mailbox: mailbox.as_ref(),
            stop: &stop,
            stats: &stats,
            pace,
            frame_slot: Duration::from_secs_f64(1.0 / f64::from(clip.fps.max(1))),
            next_tick: Instant::now(),
            generation: 1,
        };

        while !stop.load(Ordering::Acquire) {
            let mut decoder = match Decoder::new() {
                Ok(decoder) => decoder,
                Err(error) => {
                    stats.note_error(format!("no pude reabrir el decoder: {error}"));
                    return;
                }
            };
            if let Err(error) = publish_loop(&mut decoder, &clip, &mut play) {
                stats.decode_errors.fetch_add(1, Ordering::Relaxed);
                stats.note_error(error);
                return;
            }
        }
    })
}

struct Playback<'a> {
    mailbox: &'a dyn FrameMailbox,
    stop: &'a AtomicBool,
    stats: &'a DecodeStats,
    pace: bool,
    frame_slot: Duration,
    next_tick: Instant,
    generation: u64,
}

fn publish_loop(
    decoder: &mut Decoder,
    clip: &EncodedClip,
    play: &mut Playback<'_>,
) -> Result<(), String> {
    for packet in nal_units(&clip.annex_b) {
        if play.stop.load(Ordering::Acquire) {
            return Ok(());
        }
        match decoder.decode(packet) {
            Ok(Some(yuv)) => {
                publish_one(&yuv, clip, play)?;
                play.stats.decoded.fetch_add(1, Ordering::Relaxed);
                pace_until(play);
            }
            Ok(None) => {}
            Err(error) => {
                play.stats.decode_errors.fetch_add(1, Ordering::Relaxed);
                play.stats.note_error(format!("decode: {error}"));
            }
        }
    }
    if play.stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let flushed = decoder
        .flush_remaining()
        .map_err(|error| format!("flush: {error}"))?;
    for yuv in &flushed {
        if play.stop.load(Ordering::Acquire) {
            return Ok(());
        }
        publish_one(yuv, clip, play)?;
        play.stats.decoded.fetch_add(1, Ordering::Relaxed);
        pace_until(play);
    }
    Ok(())
}

fn publish_one(
    yuv: &openh264::decoder::DecodedYUV<'_>,
    clip: &EncodedClip,
    play: &mut Playback<'_>,
) -> Result<(), String> {
    let mut frame = owned_frame(yuv, 0)?;
    frame.generation = play.generation;
    let index = play.generation.saturating_sub(1);
    frame.pts_us = index.saturating_mul(1_000_000) / u64::from(clip.fps.max(1));
    play.generation = play.generation.saturating_add(1);
    play.mailbox.publish(frame);
    Ok(())
}

fn pace_until(play: &mut Playback<'_>) {
    if !play.pace {
        return;
    }
    let now = Instant::now();
    // Más de un slot atrás: el reloj quedó en el pasado y los frames
    // siguientes saldrían en ráfaga, todos contados como descarte.
    if now.saturating_duration_since(play.next_tick) > play.frame_slot {
        play.next_tick = now;
        return;
    }
    play.next_tick += play.frame_slot;
    while Instant::now() < play.next_tick {
        if play.stop.load(Ordering::Acquire) {
            return;
        }
        let remaining = play.next_tick.saturating_duration_since(Instant::now());
        thread::sleep(remaining.min(Duration::from_millis(5)));
    }
}

fn fill_bars(rgb: &mut [u8], width: u32, height: u32, frame: u32) {
    let bar_w = (width / BARS.len() as u32).max(1);
    let row_bytes = width as usize * 3;
    let mut row = vec![0u8; row_bytes];
    for x in 0..width {
        let color = BARS[usize::try_from(x / bar_w).unwrap_or(0) % BARS.len()];
        let offset = x as usize * 3;
        row[offset] = color[0];
        row[offset + 1] = color[1];
        row[offset + 2] = color[2];
    }
    for y in 0..height {
        let start = y as usize * row_bytes;
        rgb[start..start + row_bytes].copy_from_slice(&row);
    }

    let side = (width / 12).max(8);
    let max_x = width.saturating_sub(side);
    let step = (width / 30).max(1);
    let x0 = if max_x == 0 {
        0
    } else {
        (frame.saturating_mul(step)) % max_x
    };
    let y0 = height / 3;
    let y1 = y0.saturating_add(side).min(height);
    let x1 = x0.saturating_add(side).min(width);
    for y in y0..y1 {
        for x in x0..x1 {
            let offset = (y * width + x) as usize * 3;
            rgb[offset] = 255;
            rgb[offset + 1] = 255;
            rgb[offset + 2] = 255;
        }
    }
}

/// `true` si el frame BGRA no es un color plano.
pub fn more_than_one_color(bgra: &[u8]) -> bool {
    let Some(first) = bgra.get(..4) else {
        return false;
    };
    bgra.as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel.as_slice() != first)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use super::{
        ClipSpec, DecodeStats, Playback, decode_clip, encode_clip, more_than_one_color, pace_until,
    };
    use crate::mailbox::ArcSwapMailbox;

    #[test]
    fn el_clip_chico_se_decodifica_y_cambia() {
        let clip = encode_clip(&ClipSpec {
            width: 64,
            height: 48,
            frames: 3,
            fps: 30,
        })
        .expect("encode");
        assert!(clip.annex_b.len() > 32, "bitstream vacío");
        let frames = decode_clip(&clip).expect("decode");
        assert_eq!(
            frames.len(),
            3,
            "se esperaban 3 frames, llegaron {}",
            frames.len()
        );
        assert_eq!((frames[0].width, frames[0].height), (64, 48));
        assert!(frames[0].bytes_match());
        assert!(
            frames[0].with_bytes(more_than_one_color),
            "el frame salió de un solo color"
        );
        let moved = frames[0].with_bytes(|first| frames[2].with_bytes(|third| first != third));
        assert!(moved, "el cuadrado blanco no se movió");
        // Rojo de la primera barra: en BGRA el byte 2 es R y tiene que ganar al B.
        let pixel = frames[0].with_bytes(|bgra| bgra[..4].to_vec());
        assert!(
            pixel[2] > pixel[0],
            "esperaba R > B en la barra roja, llegó {pixel:?}"
        );
    }

    #[test]
    fn un_atraso_grande_no_deja_el_reloj_en_el_pasado() {
        let stop = AtomicBool::new(false);
        let stats = DecodeStats::new();
        let mailbox = ArcSwapMailbox::new();
        let slot = Duration::from_millis(33);
        let mut play = Playback {
            mailbox: &mailbox,
            stop: &stop,
            stats: &stats,
            pace: true,
            frame_slot: slot,
            next_tick: Instant::now() - Duration::from_millis(200),
            generation: 1,
        };
        let started = Instant::now();
        pace_until(&mut play);
        assert!(
            started.elapsed() < Duration::from_millis(40),
            "reacomodar el reloj no tiene que dormir el atraso entero"
        );
        let now = Instant::now();
        assert!(
            play.next_tick <= now && now.saturating_duration_since(play.next_tick) < slot,
            "el próximo tick quedó en el pasado"
        );
    }
}
