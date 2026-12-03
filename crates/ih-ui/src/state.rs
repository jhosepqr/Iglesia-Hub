//! Estado local de la consola.
//!
//! No habla con el motor. Un click elige la previa, «Mandar a programa»
//! copia esa previa, y las flechas se mueven solo dentro del show elegido.
//! Mandar a programa o a negro arranca un fundido. Los faders, el mute y el
//! medidor también viven acá: la ventana solo los pinta.

use std::time::Duration;

use crate::library::Piece;
use crate::mock::{Show, demo_shows, show, slide};

/// Duración del fundido entre el programa anterior y el nuevo.
///
/// Es la perilla del prototipo. Los tests de inicio, mitad y fin usan este valor.
pub const FADE_MS: u64 = 300;

/// Fundido. `FADE_MS` milisegundos.
pub const FADE: Duration = Duration::from_millis(FADE_MS);

/// Frecuencia del seno izquierdo del medidor, en hertz.
pub const METER_LEFT_HZ: f64 = 1.5;

/// Frecuencia del seno derecho del medidor, en hertz.
pub const METER_RIGHT_HZ: f64 = 2.3;

/// Fase del seno derecho, en radianes.
pub const METER_RIGHT_PHASE: f64 = 0.7;

/// Frecuencia a la que el medidor mira la señal. No es el vsync.
///
/// En `windows-latest` el present de la consola, en el raster de software,
/// cuesta más que el de una ventana vacía avisada a la misma frecuencia.
/// A 30 Hz esa ventana ya pasaba el 25 % de un núcleo y la consola quedaba
/// 87 puntos arriba. A 2 Hz una corrida dejó la consola 10,4 puntos arriba
/// y la otra 3,7: el margen es 10 y la muestra se mueve. 1 Hz entra.
/// Es el gate de CI. En la Etapa 3, en la Iris Xe, vuelve a por lo menos
/// 15 a 20 Hz, ideal 30 (BUGS.md M21). Si ahí también sale caro, no se
/// baja la frecuencia: redibujo parcial o el costo por cuadro de GPUI.
pub const METER_HZ: u64 = 1;

/// Pausa entre avisos del medidor. `1000 / METER_HZ` milisegundos.
pub const METER_TICK: Duration = Duration::from_millis(1000 / METER_HZ);

/// Show y diapositiva elegidos. Los índices siguen el orden de [`Show::playback`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub show: usize,
    pub slide: usize,
}

/// Lo que un monitor tiene que pintar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Monitor {
    /// Todavía no hay previa.
    Empty,
    /// Programa en negro, después de limpiar o antes del primer envío.
    Black,
    Image(std::path::PathBuf),
    Video(std::path::PathBuf),
    Audio(std::path::PathBuf),
    Document {
        path: std::path::PathBuf,
        page: usize,
    },
    /// Una diapositiva del show.
    Slide {
        title: String,
        group: String,
        lines: Vec<String>,
        /// Índice dentro de [`Show::playback`], desde cero.
        index: usize,
        count: usize,
    },
}

/// Una capa del programa, con su opacidad de 0 a 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub monitor: Monitor,
    pub opacity: f32,
}

/// Lo que el monitor de programa pinta en un instante.
///
/// `progress` es `None` cuando no hay un fundido en curso. Durante el fundido
/// va de 0 (todavía se ve el contenido anterior) a menos de 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub progress: Option<f32>,
    pub layers: Vec<Layer>,
}

/// Un fader. El nivel es lineal, de 0 (silencio) a 1 (0 dB).
#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    name: &'static str,
    level: f32,
    muted: bool,
}

impl Channel {
    fn new(name: &'static str, level: f32) -> Self {
        Self {
            name,
            level,
            muted: false,
        }
    }

    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    #[must_use]
    pub fn level(&self) -> f32 {
        self.level
    }

    #[must_use]
    pub fn is_muted(&self) -> bool {
        self.muted
    }

    /// Nivel que sale al medidor. Muteado es silencio, aunque el fader esté arriba.
    #[must_use]
    pub fn effective(&self) -> f32 {
        if self.muted { 0.0 } else { self.level }
    }
}

/// Los tres canales de mentira y la señal del medidor.
#[derive(Debug, Clone, PartialEq)]
pub struct Mixer {
    channels: [Channel; 3],
}

impl Mixer {
    #[must_use]
    pub fn demo() -> Self {
        Self {
            channels: [
                Channel::new("Pista", 0.72),
                Channel::new("Micrófono", 0.46),
                Channel::new("Ambiente", 0.3),
            ],
        }
    }

    #[must_use]
    pub fn channels(&self) -> &[Channel] {
        &self.channels
    }

    /// Deja el nivel entre 0 y 1. `None` si el canal no existe.
    pub fn set_level(&mut self, index: usize, level: f32) -> Option<f32> {
        let channel = self.channels.get_mut(index)?;
        channel.level = clamp_level(level);
        Some(channel.level)
    }

    /// Invierte el mute. `None` si el canal no existe.
    pub fn toggle_mute(&mut self, index: usize) -> Option<bool> {
        let channel = self.channels.get_mut(index)?;
        channel.muted = !channel.muted;
        Some(channel.muted)
    }

    /// Mutea los tres canales. El nivel de cada fader queda donde estaba.
    pub fn mute_all(&mut self) {
        for channel in &mut self.channels {
            channel.muted = true;
        }
    }

    /// Promedio de los niveles efectivos, recortado a 1.
    #[must_use]
    pub fn meter_gain(&self) -> f32 {
        let sum: f32 = self.channels.iter().map(Channel::effective).sum();
        (sum / self.channels.len() as f32).clamp(0.0, 1.0)
    }

    /// Dos barras. Cada una es un seno rectificado, escalado por [`Self::meter_gain`].
    #[must_use]
    pub fn meters(&self, now: Duration) -> [f32; 2] {
        meter_levels(self.meter_gain(), now)
    }

    /// 0 arriba del recorrido, 1 abajo. Fuera del track, queda en el extremo.
    #[must_use]
    pub fn level_from_track(ratio_from_top: f32) -> f32 {
        clamp_level(1.0 - ratio_from_top)
    }
}

/// dB del nivel lineal. 1 es 0 dB. 0 es silencio, sin número.
#[must_use]
pub fn gain_to_db(level: f32) -> Option<f32> {
    let level = clamp_level(level);
    if level <= f32::EPSILON {
        None
    } else {
        Some(20.0 * level.log10())
    }
}

/// Etiqueta del fader. Usa coma decimal y el signo menos tipográfico.
#[must_use]
pub fn format_db(level: f32) -> String {
    let Some(db) = gain_to_db(level) else {
        return "−∞".to_string();
    };
    if db.abs() < 0.05 {
        return "0 dB".to_string();
    }
    let mut text = format!("{db:.1}").replace('.', ",");
    if let Some(rest) = text.strip_prefix('-') {
        text = format!("−{rest}");
    }
    format!("{text} dB")
}

fn clamp_level(level: f32) -> f32 {
    if level.is_nan() {
        0.0
    } else {
        level.clamp(0.0, 1.0)
    }
}

/// Hay señal para el medidor. En silencio no hace falta avisarlo.
#[must_use]
pub fn meter_is_live(gain: f32) -> bool {
    gain > 0.0
}

/// Alto de la pista del medidor, en píxeles. El aviso usa este paso.
pub const METER_BAR_PX: f32 = 160.0;

/// Píxeles de una barra para un nivel de 0 a 1.
#[must_use]
pub fn meter_bar_px(level: f32) -> i32 {
    (METER_BAR_PX * clamp_level(level)).round() as i32
}

/// Alguna barra se movió al menos un píxel.
#[must_use]
pub fn meter_bars_moved(before: [i32; 2], after: [i32; 2]) -> bool {
    before[0].abs_diff(after[0]) >= 1 || before[1].abs_diff(after[1]) >= 1
}

/// Dos barras a partir de la ganancia ya promediada.
#[must_use]
pub fn meter_levels(gain: f32, now: Duration) -> [f32; 2] {
    let gain = clamp_level(gain);
    [
        pulse(now, METER_LEFT_HZ, 0.0) * gain,
        pulse(now, METER_RIGHT_HZ, METER_RIGHT_PHASE) * gain,
    ]
}

/// Qué fader queda agarrado después de un click izquierdo.
///
/// El click siempre suelta el anterior. Si cae sobre un fader, ese queda
/// agarrado. Un mouse-up perdido afuera de la ventana no deja el fader
/// pegado: el próximo click, aunque sea en una tarjeta, lo suelta.
#[must_use]
pub fn grab_after(_previous: Option<usize>, down_in_fader: Option<usize>) -> Option<usize> {
    down_in_fader
}

/// El arrastre mueve ese fader solo con el botón izquierdo todavía abajo.
#[must_use]
pub fn drag_follows(grab: Option<usize>, index: usize, left_held: bool) -> bool {
    left_held && grab == Some(index)
}

fn pulse(now: Duration, hz: f64, phase: f64) -> f32 {
    let t = now.as_secs_f64();
    (t.mul_add(std::f64::consts::TAU * hz, phase)).sin().abs() as f32
}

#[derive(Debug, Clone, PartialEq)]
struct Fade {
    from: Vec<Layer>,
    to: Monitor,
    start: Duration,
}

/// Previa, programa, fundido y el catálogo de shows de mentira.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsoleState {
    shows: Vec<Show>,
    initial_shows: usize,
    preview: Option<Slot>,
    program: Option<Slot>,
    preview_media: Vec<Monitor>,
    preview_media_index: usize,
    program_media: Option<Monitor>,
    fade: Option<Fade>,
    mixer: Mixer,
}

impl ConsoleState {
    #[must_use]
    pub fn new(shows: Vec<Show>) -> Self {
        Self {
            initial_shows: shows.len(),
            shows,
            preview: None,
            program: None,
            preview_media: Vec::new(),
            preview_media_index: 0,
            program_media: None,
            fade: None,
            mixer: Mixer::demo(),
        }
    }

    #[must_use]
    pub fn demo() -> Self {
        Self::new(demo_shows())
    }

    #[must_use]
    pub fn shows(&self) -> &[Show] {
        &self.shows
    }

    #[must_use]
    pub fn preview_slot(&self) -> Option<Slot> {
        self.preview
    }

    #[must_use]
    pub fn program_slot(&self) -> Option<Slot> {
        self.program
    }

    #[must_use]
    pub fn preview_monitor(&self) -> Monitor {
        self.preview_media
            .get(self.preview_media_index)
            .cloned()
            .unwrap_or_else(|| paint(&self.shows, self.preview, false))
    }

    #[must_use]
    pub fn program_monitor(&self) -> Monitor {
        self.program_media
            .clone()
            .unwrap_or_else(|| paint(&self.shows, self.program, true))
    }

    /// Agrega la pieza cargada y la pone en la previa, en la primera diapositiva.
    ///
    /// Reutiliza un slot dinámico libre y conserva el slot al aire.
    pub fn install_preview(&mut self, piece: Piece) {
        self.clear_preview();
        let slides = piece
            .slides
            .iter()
            .enumerate()
            .map(|(index, slide_piece)| {
                let lines: Vec<&str> = slide_piece.lines.iter().map(String::as_str).collect();
                slide(&format!("pieza-{index}"), &slide_piece.group, &lines)
            })
            .collect();
        let piece = show(&piece.title, &piece.title, &piece.artist, slides);
        let index = (self.initial_shows..self.shows.len())
            .find(|&index| self.program.is_none_or(|slot| slot.show != index))
            .unwrap_or(self.shows.len());
        if index == self.shows.len() {
            self.shows.push(piece);
        } else {
            self.shows[index] = piece;
        }
        self.preview = Some(Slot {
            show: index,
            slide: 0,
        });
    }

    pub fn preview_image(&mut self, path: std::path::PathBuf) {
        self.preview_media_list(vec![Monitor::Image(path)]);
    }

    pub fn preview_video(&mut self, path: std::path::PathBuf) {
        self.preview_media_list(vec![Monitor::Video(path)]);
    }

    pub fn preview_audio(&mut self, path: std::path::PathBuf) {
        self.preview_media_list(vec![Monitor::Audio(path)]);
    }

    pub(crate) fn preview_media_list(&mut self, media: Vec<Monitor>) {
        self.preview = None;
        self.preview_media = media;
        self.preview_media_index = 0;
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))]
    pub(crate) fn select_media(&mut self, index: usize) {
        if index < self.preview_media.len() {
            self.preview_media_index = index;
        }
    }

    #[cfg(any(
        test,
        target_os = "linux",
        target_os = "freebsd",
        target_os = "windows"
    ))]
    pub(crate) fn preview_media_position(&self) -> Option<(usize, usize)> {
        let count = self.preview_media.len();
        (count > 1).then_some((self.preview_media_index + 1, count))
    }

    /// Saca la previa. El programa no se toca.
    pub fn clear_preview(&mut self) {
        self.preview = None;
        self.preview_media.clear();
        self.preview_media_index = 0;
    }

    /// Pone el show en la previa, en la primera diapositiva.
    ///
    /// Si ya era la previa, deja la diapositiva donde estaba.
    /// Un índice fuera de rango no cambia nada.
    pub fn select(&mut self, show: usize) -> bool {
        if show >= self.shows.len() {
            return false;
        }
        if self.preview.is_some_and(|slot| slot.show == show) {
            return true;
        }
        self.clear_preview();
        self.preview = Some(Slot { show, slide: 0 });
        true
    }

    /// Copia la previa al programa y arranca el fundido. Sin previa, no cambia nada.
    pub fn take_at(&mut self, now: Duration) -> bool {
        if self.preview.is_none() && self.preview_media.is_empty() {
            return false;
        }
        let next_media = self.preview_media.get(self.preview_media_index).cloned();
        let cut = matches!(self.program_media, Some(Monitor::Document { .. }))
            || matches!(next_media, Some(Monitor::Document { .. }));
        let from = (!cut).then(|| self.picture(now).layers);
        self.program = self.preview;
        self.program_media = next_media;
        if let Some(from) = from {
            self.fade_to(from, self.program_monitor(), now);
        } else {
            self.fade = None;
        }
        true
    }

    /// Igual que [`Self::take_at`] en el instante cero. Lo usan los tests que no miran el fundido.
    pub fn take(&mut self) -> bool {
        self.take_at(Duration::ZERO)
    }

    /// Programa en negro, con fundido. La previa no se toca.
    pub fn clear_at(&mut self, now: Duration) {
        let from = (!matches!(self.program_media, Some(Monitor::Document { .. })))
            .then(|| self.picture(now).layers);
        self.program = None;
        self.program_media = None;
        if let Some(from) = from {
            self.fade_to(from, self.program_monitor(), now);
        } else {
            self.fade = None;
        }
    }

    /// Igual que [`Self::clear_at`] en el instante cero.
    pub fn clear(&mut self) {
        self.clear_at(Duration::ZERO);
    }

    /// Click doble: elige el show y lo manda al programa.
    pub fn send_at(&mut self, show: usize, now: Duration) -> bool {
        if !self.select(show) {
            return false;
        }
        self.take_at(now)
    }

    /// Igual que [`Self::send_at`] en el instante cero.
    pub fn send(&mut self, show: usize) -> bool {
        self.send_at(show, Duration::ZERO)
    }

    /// Capas del programa en `now`. El slot lógico ya es el destino; esto es el fundido.
    #[must_use]
    pub fn picture(&self, now: Duration) -> Picture {
        let Some(fade) = &self.fade else {
            return still(self.program_monitor());
        };
        let t = fade_progress(fade.start, now);
        if t >= 1.0 {
            return still(fade.to.clone());
        }
        Picture {
            progress: Some(t),
            layers: mix(&fade.from, &fade.to, t),
        }
    }

    #[must_use]
    pub fn mixer(&self) -> &Mixer {
        &self.mixer
    }

    pub fn set_fader(&mut self, index: usize, level: f32) -> Option<f32> {
        self.mixer.set_level(index, level)
    }

    pub fn toggle_mute(&mut self, index: usize) -> Option<bool> {
        self.mixer.toggle_mute(index)
    }

    /// Mutea los tres canales. Los faders no se mueven y el medidor queda en silencio.
    pub fn mute_all(&mut self) {
        self.mixer.mute_all();
    }

    #[must_use]
    pub fn meters(&self, now: Duration) -> [f32; 2] {
        self.mixer.meters(now)
    }

    fn fade_to(&mut self, from: Vec<Layer>, to: Monitor, now: Duration) {
        if already_showing(&from, &to) {
            self.fade = None;
            return;
        }
        self.fade = Some(Fade {
            from,
            to,
            start: now,
        });
    }

    /// Diapositiva siguiente de la previa. En la última, no se mueve.
    pub fn preview_next(&mut self) -> bool {
        self.step(1)
    }

    /// Diapositiva anterior de la previa. En la primera, no se mueve.
    pub fn preview_prev(&mut self) -> bool {
        self.step(-1)
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))]
    pub(crate) fn set_document_page(&mut self, index: usize) {
        if let Some(Monitor::Document { page, .. }) =
            self.preview_media.get_mut(self.preview_media_index)
        {
            *page = index;
        }
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))]
    pub(crate) fn preview_cues(&self) -> Vec<(String, String)> {
        let Some(show) = self.preview.and_then(|slot| self.shows.get(slot.show)) else {
            return Vec::new();
        };
        show.playback()
            .iter()
            .map(|slide| {
                let first_line = slide
                    .plain_lines()
                    .into_iter()
                    .find(|line| !line.trim().is_empty());
                (slide.group.clone(), first_line.unwrap_or_default())
            })
            .collect()
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))]
    pub(crate) fn select_preview_slide(&mut self, index: usize) {
        if let Some(slot) = &mut self.preview
            && index < self.shows[slot.show].playback().len()
        {
            slot.slide = index;
        }
    }

    fn step(&mut self, delta: i32) -> bool {
        if !self.preview_media.is_empty() {
            if matches!(
                self.preview_media.get(self.preview_media_index),
                Some(Monitor::Document { .. })
            ) {
                return false;
            }
            let Some(index) = self.preview_media_index.checked_add_signed(delta as isize) else {
                return false;
            };
            if index >= self.preview_media.len() {
                return false;
            }
            self.preview_media_index = index;
            return true;
        }
        let Some(slot) = self.preview else {
            return false;
        };
        let Some(show) = self.shows.get(slot.show) else {
            return false;
        };
        let count = show.playback().len();
        if count == 0 {
            return false;
        }
        let next = i64::from(delta) + i64::try_from(slot.slide).unwrap_or(i64::MAX);
        if next < 0 || next >= i64::try_from(count).unwrap_or(i64::MAX) {
            return false;
        }
        let Some(slide) = usize::try_from(next).ok() else {
            return false;
        };
        self.preview = Some(Slot {
            show: slot.show,
            slide,
        });
        true
    }
}

fn paint(shows: &[Show], slot: Option<Slot>, black_if_empty: bool) -> Monitor {
    let Some(slot) = slot else {
        return if black_if_empty {
            Monitor::Black
        } else {
            Monitor::Empty
        };
    };
    let Some(show) = shows.get(slot.show) else {
        return if black_if_empty {
            Monitor::Black
        } else {
            Monitor::Empty
        };
    };
    let slides = show.playback();
    let count = slides.len();
    let Some(slide) = slides.get(slot.slide) else {
        return Monitor::Slide {
            title: show.title().to_string(),
            group: String::new(),
            lines: Vec::new(),
            index: slot.slide,
            count,
        };
    };
    Monitor::Slide {
        title: show.title().to_string(),
        group: slide.group.clone(),
        lines: slide.plain_lines(),
        index: slot.slide,
        count,
    }
}

fn still(monitor: Monitor) -> Picture {
    Picture {
        progress: None,
        layers: vec![Layer {
            monitor,
            opacity: 1.0,
        }],
    }
}

fn fade_progress(start: Duration, now: Duration) -> f32 {
    if now <= start {
        return 0.0;
    }
    let elapsed = now.saturating_sub(start).as_millis();
    let total = FADE.as_millis();
    if total == 0 || elapsed >= total {
        1.0
    } else {
        elapsed as f32 / total as f32
    }
}

// BUGS.md M13: no tira capas por debajo de 1/255 ni corta la lista en tres.
fn mix(from: &[Layer], to: &Monitor, t: f32) -> Vec<Layer> {
    let keep = 1.0 - t;
    let mut layers = Vec::with_capacity(from.len() + 1);
    for layer in from {
        let opacity = layer.opacity * keep;
        if opacity > 0.0 {
            layers.push(Layer {
                monitor: layer.monitor.clone(),
                opacity,
            });
        }
    }
    layers.push(Layer {
        monitor: to.clone(),
        opacity: t,
    });
    layers
}

fn already_showing(from: &[Layer], to: &Monitor) -> bool {
    let mut saw = false;
    for layer in from {
        if layer.opacity <= 0.0 {
            continue;
        }
        if saw || layer.monitor != *to || (layer.opacity - 1.0).abs() > 1e-3 {
            return false;
        }
        saw = true;
    }
    saw
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        Channel, ConsoleState, FADE_MS, METER_BAR_PX, METER_HZ, METER_TICK, Mixer, Monitor,
        Picture, Slot, drag_follows, format_db, gain_to_db, grab_after, meter_bar_px,
        meter_bars_moved, meter_is_live, meter_levels,
    };
    use crate::mock::{Layout, Show, SlideData, show, slide};

    fn dos() -> ConsoleState {
        ConsoleState::new(vec![
            show(
                "a",
                "Primero",
                "",
                vec![
                    slide("a1", "Uno", &["alfa"]),
                    slide("a2", "Dos", &["beta"]),
                    slide("a3", "Tres", &["gamma"]),
                ],
            ),
            show("b", "Segundo", "", vec![slide("b1", "Solo", &["delta"])]),
        ])
    }

    fn slide_de(monitor: &Monitor) -> (usize, Vec<String>) {
        match monitor {
            Monitor::Slide { index, lines, .. } => (*index, lines.clone()),
            Monitor::Empty
            | Monitor::Black
            | Monitor::Image(_)
            | Monitor::Video(_)
            | Monitor::Document { .. }
            | Monitor::Audio(_) => {
                panic!("se esperaba una diapositiva")
            }
        }
    }

    #[test]
    fn seleccionar_carga_la_previa_y_deja_el_programa_en_negro() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 0 }));
        assert_eq!(estado.program_slot(), None);
        assert!(matches!(estado.program_monitor(), Monitor::Black));
        let (index, lines) = slide_de(&estado.preview_monitor());
        assert_eq!(index, 0);
        assert_eq!(lines, vec!["alfa".to_string()]);
    }

    #[test]
    fn seleccionar_fuera_de_rango_no_cambia_nada() {
        let mut estado = dos();
        assert!(estado.select(1));
        assert!(!estado.select(2));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 1, slide: 0 }));
        assert_eq!(estado.program_slot(), None);
    }

    #[test]
    fn seleccionar_otro_show_vuelve_a_la_primera_diapositiva() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.preview_next());
        assert!(estado.select(1));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 1, slide: 0 }));
    }

    #[test]
    fn seleccionar_el_mismo_show_conserva_la_diapositiva() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.preview_next());
        assert!(estado.select(0));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 1 }));
    }

    #[test]
    fn mandar_a_programa_copia_la_previa() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.preview_next());
        assert!(estado.take());
        assert_eq!(estado.program_slot(), Some(Slot { show: 0, slide: 1 }));
        let (_, lines) = slide_de(&estado.program_monitor());
        assert_eq!(lines, vec!["beta".to_string()]);
    }

    #[test]
    fn avanzar_la_previa_no_mueve_el_programa() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.take());
        assert!(estado.preview_next());
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 1 }));
        assert_eq!(estado.program_slot(), Some(Slot { show: 0, slide: 0 }));
    }

    #[test]
    fn mandar_sin_previa_no_cambia_el_programa() {
        let mut estado = dos();
        assert!(!estado.take());
        assert_eq!(estado.program_slot(), None);
        assert!(matches!(estado.program_monitor(), Monitor::Black));
    }

    #[test]
    fn negro_limpia_el_programa_y_deja_la_previa() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.take());
        estado.clear();
        assert_eq!(estado.program_slot(), None);
        assert!(matches!(estado.program_monitor(), Monitor::Black));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 0 }));
        assert!(estado.take());
        assert_eq!(estado.program_slot(), Some(Slot { show: 0, slide: 0 }));
    }

    #[test]
    fn siguiente_en_el_ultimo_slide_no_avanza() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.preview_next());
        assert!(estado.preview_next());
        assert!(!estado.preview_next());
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 2 }));
    }

    #[test]
    fn anterior_en_el_primero_no_retrocede() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(!estado.preview_prev());
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 0 }));
        assert!(estado.preview_next());
        assert!(estado.preview_prev());
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 0 }));
    }

    #[test]
    fn flechas_sin_previa_no_hacen_nada() {
        let mut estado = dos();
        assert!(!estado.preview_next());
        assert!(!estado.preview_prev());
        assert_eq!(estado.preview_slot(), None);
    }

    #[test]
    fn un_solo_slide_no_se_sale() {
        let mut estado = dos();
        assert!(estado.select(1));
        assert!(!estado.preview_next());
        assert!(!estado.preview_prev());
        assert_eq!(estado.preview_slot(), Some(Slot { show: 1, slide: 0 }));
    }

    #[test]
    fn el_doble_click_manda_el_show_a_programa() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.preview_next());
        assert!(estado.send(0));
        assert_eq!(estado.program_slot(), Some(Slot { show: 0, slide: 1 }));
        assert!(estado.send(1));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 1, slide: 0 }));
        assert_eq!(estado.program_slot(), Some(Slot { show: 1, slide: 0 }));
    }

    #[test]
    fn el_doble_click_fuera_de_rango_no_pisa_la_previa() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.take());
        assert!(!estado.send(9));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 0 }));
        assert_eq!(estado.program_slot(), Some(Slot { show: 0, slide: 0 }));
    }

    #[test]
    fn el_orden_lo_marca_el_layout() {
        let show = Show {
            name: "ensayo".to_string(),
            meta: crate::mock::Meta {
                title: "Ensayo".to_string(),
                artist: String::new(),
            },
            slides: vec![
                slide("a", "Uno", &["primero"]),
                slide("b", "Dos", &["segundo"]),
            ],
            layouts: vec![Layout {
                id: "l".to_string(),
                name: "Principal".to_string(),
                slides: vec![
                    SlideData {
                        id: "z".to_string(),
                    },
                    SlideData {
                        id: "b".to_string(),
                    },
                    SlideData {
                        id: "a".to_string(),
                    },
                ],
            }],
        };
        assert_eq!(
            show.playback()
                .iter()
                .map(|slide| slide.id.as_str())
                .collect::<Vec<_>>(),
            vec!["b", "a"]
        );
        let mut estado = ConsoleState::new(vec![show]);
        assert!(estado.select(0));
        let (_, lines) = slide_de(&estado.preview_monitor());
        assert_eq!(lines, vec!["segundo".to_string()]);
        assert!(estado.preview_next());
        let (_, lines) = slide_de(&estado.preview_monitor());
        assert_eq!(lines, vec!["primero".to_string()]);
        assert!(!estado.preview_next());
    }

    #[test]
    fn sin_layout_usa_el_orden_del_vec() {
        let show = Show {
            name: "suelto".to_string(),
            meta: crate::mock::Meta::default(),
            slides: vec![slide("a", "", &["uno"]), slide("b", "", &["dos"])],
            layouts: Vec::new(),
        };
        let mut estado = ConsoleState::new(vec![show]);
        assert!(estado.select(0));
        let (index, lines) = slide_de(&estado.preview_monitor());
        assert_eq!(index, 0);
        assert_eq!(lines, vec!["uno".to_string()]);
        assert_eq!(
            match estado.preview_monitor() {
                Monitor::Slide { title, .. } => title,
                Monitor::Empty
                | Monitor::Black
                | Monitor::Image(_)
                | Monitor::Video(_)
                | Monitor::Document { .. }
                | Monitor::Audio(_) => String::new(),
            },
            "suelto"
        );
    }

    #[test]
    fn el_mock_tiene_tildes_y_enie() {
        let estado = ConsoleState::demo();
        assert!((4..=6).contains(&estado.shows().len()));
        let mut enie = false;
        let mut tilde = false;
        for show in estado.shows() {
            assert!(!show.title().is_empty());
            for line in show
                .playback()
                .into_iter()
                .flat_map(|slide| slide.plain_lines())
            {
                if line.chars().any(|c| c == 'ñ' || c == 'Ñ') {
                    enie = true;
                }
                if line.chars().any(|c| "áéíóúÁÉÍÓÚ".contains(c)) {
                    tilde = true;
                }
            }
        }
        assert!(enie, "el mock tiene que incluir una eñe");
        assert!(tilde, "el mock tiene que incluir una tilde");

        let index = estado
            .shows()
            .iter()
            .position(|show| {
                show.playback()
                    .first()
                    .is_some_and(|slide| slide.plain_lines().iter().any(|line| line.contains('ñ')))
            })
            .expect("una eñe en la primera diapositiva");
        let mut estado = estado;
        assert!(estado.select(index));
        let (_, lines) = slide_de(&estado.preview_monitor());
        assert!(lines.iter().any(|line| line.contains('ñ')));
    }

    fn linea(picture: &Picture, index: usize) -> Option<&str> {
        match picture.layers.get(index).map(|layer| &layer.monitor) {
            Some(Monitor::Slide { lines, .. }) => lines.first().map(String::as_str),
            Some(
                Monitor::Empty
                | Monitor::Black
                | Monitor::Image(_)
                | Monitor::Video(_)
                | Monitor::Document { .. }
                | Monitor::Audio(_),
            )
            | None => None,
        }
    }

    #[test]
    fn el_fundido_dura_300_ms() {
        assert_eq!(FADE_MS, 300);
    }

    #[test]
    fn el_fundido_empieza_en_el_contenido_anterior() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.take_at(Duration::ZERO));
        let foto = estado.picture(Duration::ZERO);
        assert_eq!(foto.progress, Some(0.0));
        assert!(matches!(foto.layers[0].monitor, Monitor::Black));
        assert_eq!(foto.layers[0].opacity, 1.0);
        assert_eq!(linea(&foto, 1), Some("alfa"));
        assert_eq!(foto.layers[1].opacity, 0.0);
        let (_, lines) = slide_de(&estado.program_monitor());
        assert_eq!(lines, vec!["alfa".to_string()]);
        let (_, previa) = slide_de(&estado.preview_monitor());
        assert_eq!(previa, vec!["alfa".to_string()]);
    }

    #[test]
    fn el_fundido_va_por_la_mitad() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.take_at(Duration::ZERO));
        let foto = estado.picture(Duration::from_millis(FADE_MS / 2));
        assert_eq!(foto.progress, Some(0.5));
        assert_eq!(foto.layers.len(), 2);
        assert!(matches!(foto.layers[0].monitor, Monitor::Black));
        assert_eq!(foto.layers[0].opacity, 0.5);
        assert_eq!(linea(&foto, 1), Some("alfa"));
        assert_eq!(foto.layers[1].opacity, 0.5);
    }

    #[test]
    fn el_fundido_termina_en_el_destino() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.take_at(Duration::ZERO));
        let casi = estado.picture(Duration::from_millis(FADE_MS - 1));
        assert_eq!(casi.progress, Some(299.0 / 300.0));
        let foto = estado.picture(Duration::from_millis(FADE_MS));
        assert_eq!(foto.progress, None);
        assert_eq!(foto.layers.len(), 1);
        assert_eq!(foto.layers[0].opacity, 1.0);
        assert_eq!(linea(&foto, 0), Some("alfa"));
    }

    #[test]
    fn un_fundido_interrumpido_arranca_de_nuevo() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.take_at(Duration::ZERO));
        let mitad = Duration::from_millis(FADE_MS / 2);
        assert!(estado.select(1));
        assert!(estado.take_at(mitad));

        let corte = estado.picture(mitad);
        assert_eq!(corte.progress, Some(0.0));
        assert_eq!(corte.layers.len(), 3);
        assert!(matches!(corte.layers[0].monitor, Monitor::Black));
        assert_eq!(corte.layers[0].opacity, 0.5);
        assert_eq!(linea(&corte, 1), Some("alfa"));
        assert_eq!(corte.layers[1].opacity, 0.5);
        assert_eq!(linea(&corte, 2), Some("delta"));
        assert_eq!(corte.layers[2].opacity, 0.0);

        let medio = estado.picture(Duration::from_millis(FADE_MS));
        assert_eq!(medio.progress, Some(0.5));
        assert_eq!(medio.layers[0].opacity, 0.25);
        assert_eq!(medio.layers[1].opacity, 0.25);
        assert_eq!(medio.layers[2].opacity, 0.5);

        let fin = estado.picture(mitad + Duration::from_millis(FADE_MS));
        assert_eq!(fin.progress, None);
        assert_eq!(fin.layers.len(), 1);
        assert_eq!(fin.layers[0].opacity, 1.0);
        assert_eq!(linea(&fin, 0), Some("delta"));
    }

    #[test]
    fn negro_fundido_sale_del_programa_y_no_toca_la_previa() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.take_at(Duration::ZERO));
        let listo = Duration::from_millis(FADE_MS);
        estado.clear_at(listo);
        let foto = estado.picture(listo);
        assert_eq!(foto.progress, Some(0.0));
        assert_eq!(linea(&foto, 0), Some("alfa"));
        assert_eq!(foto.layers[0].opacity, 1.0);
        assert!(matches!(foto.layers[1].monitor, Monitor::Black));
        assert_eq!(foto.layers[1].opacity, 0.0);
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 0 }));
        let fin = estado.picture(listo + Duration::from_millis(FADE_MS));
        assert_eq!(fin.progress, None);
        assert!(matches!(fin.layers[0].monitor, Monitor::Black));
    }

    #[test]
    fn limpiar_cuando_ya_esta_en_negro_no_arranca_fundido() {
        let mut estado = dos();
        estado.clear_at(Duration::ZERO);
        let foto = estado.picture(Duration::ZERO);
        assert_eq!(foto.progress, None);
        assert!(matches!(foto.layers[0].monitor, Monitor::Black));
    }

    #[test]
    fn el_fader_se_recorta_entre_cero_y_uno() {
        let mut mixer = Mixer::demo();
        assert_eq!(mixer.set_level(0, -0.2), Some(0.0));
        assert_eq!(mixer.channels()[0].level(), 0.0);
        assert_eq!(mixer.set_level(0, 1.4), Some(1.0));
        assert_eq!(mixer.channels()[0].level(), 1.0);
        assert_eq!(mixer.set_level(1, 0.25), Some(0.25));
        assert_eq!(mixer.set_level(0, f32::NAN), Some(0.0));
        assert_eq!(mixer.set_level(3, 0.5), None);
        assert_eq!(mixer.channels().len(), 3);
    }

    #[test]
    fn la_posicion_del_mouse_en_el_track_es_el_nivel() {
        assert_eq!(Mixer::level_from_track(0.0), 1.0);
        assert_eq!(Mixer::level_from_track(1.0), 0.0);
        assert_eq!(Mixer::level_from_track(0.25), 0.75);
        assert_eq!(Mixer::level_from_track(-0.4), 1.0);
        assert_eq!(Mixer::level_from_track(1.8), 0.0);
    }

    #[test]
    fn mute_all_apaga_el_medidor_y_deja_los_faders() {
        let mut estado = ConsoleState::demo();
        let niveles: Vec<f32> = estado
            .mixer()
            .channels()
            .iter()
            .map(|channel| channel.level())
            .collect();
        assert!(estado.mixer().meter_gain() > 0.0);
        estado.mute_all();
        assert!(estado.mixer().channels().iter().all(Channel::is_muted));
        assert_eq!(estado.mixer().meter_gain(), 0.0);
        assert!(!meter_is_live(estado.mixer().meter_gain()));
        let despues: Vec<f32> = estado
            .mixer()
            .channels()
            .iter()
            .map(|channel| channel.level())
            .collect();
        assert_eq!(niveles, despues);
    }

    #[test]
    fn el_mute_apaga_el_medidor_y_deja_el_fader() {
        let mut estado = ConsoleState::demo();
        assert_eq!(estado.set_fader(0, 1.0), Some(1.0));
        assert_eq!(estado.set_fader(1, 0.0), Some(0.0));
        assert_eq!(estado.set_fader(2, 0.0), Some(0.0));
        let ahora = Duration::from_millis(166);
        let antes = estado.meters(ahora);
        assert!(antes[0] > 0.05, "el seno tiene que mover el medidor");
        assert_eq!(estado.toggle_mute(0), Some(true));
        assert_eq!(estado.mixer().channels()[0].level(), 1.0);
        assert_eq!(estado.meters(ahora), [0.0, 0.0]);
        assert_eq!(estado.toggle_mute(0), Some(false));
        assert_eq!(estado.meters(ahora), antes);
        assert_eq!(estado.toggle_mute(4), None);
    }

    #[test]
    fn el_medidor_es_proporcional_al_nivel_y_cambia_con_el_tiempo() {
        let mut lleno = Mixer::demo();
        lleno.set_level(0, 1.0);
        lleno.set_level(1, 0.0);
        lleno.set_level(2, 0.0);
        let mut mitad = lleno.clone();
        assert_eq!(mitad.set_level(0, 0.5), Some(0.5));
        let ahora = Duration::from_millis(166);
        let a = lleno.meters(ahora);
        let b = mitad.meters(ahora);
        assert!(a[0] > 0.05);
        assert!((b[0] - a[0] * 0.5).abs() < 1e-4);
        assert!((b[1] - a[1] * 0.5).abs() < 1e-4);
        let despues = lleno.meters(Duration::from_millis(400));
        assert!(
            (a[0] - despues[0]).abs() > 0.05 || (a[1] - despues[1]).abs() > 0.05,
            "la señal de mentira tiene que moverse"
        );
    }

    #[test]
    fn un_click_afuera_suelta_el_fader_agarrado() {
        assert_eq!(grab_after(Some(1), None), None);
        assert_eq!(grab_after(Some(0), Some(2)), Some(2));
        assert_eq!(grab_after(None, Some(0)), Some(0));
        assert!(!drag_follows(Some(1), 1, false));
        assert!(drag_follows(Some(1), 1, true));
        assert!(!drag_follows(Some(1), 0, true));
        assert!(!drag_follows(None, 0, true));
    }

    #[test]
    fn la_barra_avisa_solo_si_se_mueve_un_pixel() {
        assert_eq!(meter_bar_px(0.0), 0);
        assert_eq!(meter_bar_px(1.0), 160);
        assert_eq!(meter_bar_px(0.5), 80);
        assert_eq!(meter_bar_px(f32::NAN), 0);
        assert!(!meter_bars_moved([80, 40], [80, 40]));
        assert!(meter_bars_moved([80, 40], [81, 40]));
        assert!(meter_bars_moved([80, 40], [80, 39]));
        let quiet = meter_levels(0.0, Duration::from_millis(0));
        assert_eq!([meter_bar_px(quiet[0]), meter_bar_px(quiet[1])], [0, 0]);
        let almost = 80.0 / METER_BAR_PX;
        assert_eq!(meter_bar_px(almost + 0.001), 80);
    }

    #[test]
    fn el_medidor_en_silencio_no_esta_vivo() {
        assert!(!meter_is_live(0.0));
        assert!(meter_is_live(0.2));
        assert_eq!(METER_HZ, 1);
        assert_eq!(METER_TICK, Duration::from_millis(1000));
        let barras = meter_levels(0.0, Duration::from_millis(166));
        assert_eq!(barras, [0.0, 0.0]);
    }

    #[test]
    fn los_db_salen_de_la_amplitud() {
        assert_eq!(gain_to_db(0.0), None);
        assert_eq!(gain_to_db(1.0), Some(0.0));
        let medio = gain_to_db(0.5).expect("0.5 tiene dB");
        assert!((medio - -6.0206).abs() < 1e-3);
        assert_eq!(format_db(0.0), "−∞");
        assert_eq!(format_db(1.0), "0 dB");
        assert_eq!(format_db(0.5), "−6,0 dB");
    }

    #[test]
    fn una_carga_conserva_la_linea_vacia_y_no_pisa_el_programa() {
        let mut estado = ConsoleState::new(Vec::new());
        let primero = crate::library::Piece {
            title: "Uno".to_owned(),
            artist: String::new(),
            slides: vec![crate::library::PieceSlide {
                group: "A".to_owned(),
                lines: vec!["hola".to_owned(), String::new(), "chau".to_owned()],
            }],
        };
        estado.install_preview(primero);
        assert!(estado.take());
        let segundo = crate::library::Piece {
            title: "Dos".to_owned(),
            artist: String::new(),
            slides: vec![crate::library::PieceSlide {
                group: "B".to_owned(),
                lines: vec!["otro".to_owned()],
            }],
        };
        estado.install_preview(segundo);
        assert_eq!(estado.preview_slot().map(|slot| slot.show), Some(1));
        assert_eq!(estado.program_slot().map(|slot| slot.show), Some(0));
        match estado.program_monitor() {
            Monitor::Slide { title, lines, .. } => {
                assert_eq!(title, "Uno");
                assert_eq!(lines, ["hola".to_owned(), String::new(), "chau".to_owned()]);
            }
            Monitor::Empty
            | Monitor::Black
            | Monitor::Image(_)
            | Monitor::Video(_)
            | Monitor::Document { .. }
            | Monitor::Audio(_) => {
                panic!("el programa se vació")
            }
        }
        estado.clear_preview();
        assert!(estado.preview_slot().is_none());
        assert_eq!(estado.program_slot().map(|slot| slot.show), Some(0));
    }
}

#[cfg(test)]
mod media_tests {
    use super::{ConsoleState, Monitor};
    use crate::library::{Piece, PieceSlide};
    use std::path::PathBuf;

    #[test]
    fn cambiar_previa_no_reemplaza_programa_y_la_memoria_de_piezas_no_crece() {
        let mut console = ConsoleState::new(Vec::new());
        for index in 0..50 {
            console.install_preview(Piece {
                title: index.to_string(),
                artist: String::new(),
                slides: vec![PieceSlide {
                    group: String::new(),
                    lines: vec![index.to_string()],
                }],
            });
            assert!(console.take());
        }
        assert_eq!(console.shows().len(), 2);
        let before = console.program_monitor();
        let path = PathBuf::from("clip.mp4");
        console.preview_video(path.clone());
        assert_eq!(console.program_monitor(), before);
        assert!(console.take());
        assert_eq!(console.program_monitor(), Monitor::Video(path));
        console.clear();
        assert_eq!(console.program_monitor(), Monitor::Black);
    }
    #[test]
    fn recorre_los_medios_sin_cambiar_el_programa() {
        let first = Monitor::Image("inicio.png".into());
        let second = Monitor::Audio("canto.wav".into());
        let mut console = ConsoleState::new(Vec::new());
        console.preview_media_list(vec![first.clone(), second.clone()]);
        assert_eq!(console.preview_media_position(), Some((1, 2)));
        assert!(!console.preview_prev());
        assert!(console.take());
        assert!(console.preview_next());
        assert_eq!(console.preview_monitor(), second);
        assert_eq!(console.program_monitor(), first);
        assert!(!console.preview_next());
        assert!(console.preview_prev());
        console.clear_preview();
        assert_eq!(console.preview_media_position(), None);
        assert_eq!(console.program_monitor(), first);
    }
}
