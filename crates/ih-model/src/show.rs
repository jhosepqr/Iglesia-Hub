//! Tipos de un `.show`, alineados con `src/types/Show.ts`.
//!
//! Cada objeto abierto guarda las claves que este modelo no nombra en
//! `extra`. No se rechazan las claves que el struct no declara: eso tiraría
//! la clave antes de que `flatten` pudiera guardarla. Sacar una clave de
//! `extra` es `shift_remove` (`Map::remove` reordena).
//!
//! Los subárboles `any` o muy anidados (`actions`, `timeline`, `timer`,
//! `clock`, …) quedan en [`serde_json::Value`]. La clave es un campo del
//! struct, no cae en `extra`, y un entero que FreeShow escribió sigue siendo
//! entero: no lo pasamos a `f64` (eso le pondría `.0`).

use crate::diag::{CollectDiagnostics, Diagnostic, join};
use crate::lenient::Lenient;
use crate::presence::Presence;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Show de FreeShow. El id de archivo vive en el sobre [`crate::ShowFile`],
/// no acá: en TypeScript `Show.id` no se persiste, pero si el JSON lo trae
/// se conserva.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Show {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub origin: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub private: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub locked: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub category: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub quick_access: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub reference: Presence<Lenient<Reference>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub settings: Presence<Lenient<ShowSettings>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub timestamps: Presence<Lenient<Timestamps>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub metadata: Presence<Lenient<Metadata>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub meta: Presence<Lenient<Meta>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub slides: Presence<Lenient<IndexMap<String, Lenient<Slide>>>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub layouts: Presence<Lenient<IndexMap<String, Lenient<Layout>>>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub media: Presence<Lenient<IndexMap<String, Lenient<Media>>>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub midi: Presence<Lenient<IndexMap<String, Value>>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Show {
    /// Origen del show. El default vive en el accessor, no en el JSON:
    /// si la clave falta, acá es `""` y al serializar no se inventa.
    #[must_use]
    pub fn origin(&self) -> &str {
        match &self.origin {
            Presence::Value(Lenient::Valid(origin) | Lenient::Duplicate { value: origin, .. }) => {
                origin.as_str()
            }
            Presence::Value(Lenient::Raw { .. }) | Presence::Absent | Presence::Null => "",
        }
    }
}

/// `reference` de un show (calendario, escritura, etc.). `data` es `any`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Reference {
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "type")]
    pub kind: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub data: Presence<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Ajustes del show. `template` es `null | id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ShowSettings {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub active_layout: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub template: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub custom_action: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub custom_fonts: Presence<Lenient<Vec<Lenient<CustomFont>>>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Fuente embebida. `type` en el JSON es `"local"` o `"google"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CustomFont {
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "type")]
    pub kind: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub path: Presence<Lenient<String>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Tiempos del show. `created`, `modified` y `used` son enteros de
/// `Date.now()` (entran en 2^53) y se guardan como [`Lenient`] de `u64`, no como
/// `f64`: un `f64` se reescribiría con `.0`. `modified` y `used` pueden ser
/// `null`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Timestamps {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub created: Presence<Lenient<u64>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub modified: Presence<Lenient<u64>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub used: Presence<Lenient<u64>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `metadata` del show. Distinto de [`Meta`] (título, CCLI, …).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub tags: Presence<Lenient<Vec<Lenient<String>>>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Metadatos de la canción o la presentación. `CCLI` conserva las mayúsculas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub number: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub title: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub artist: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub author: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub composer: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub publisher: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub copyright: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "CCLI")]
    pub ccli: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub year: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub key: Presence<Lenient<String>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Slide. `group` y `color` son `null | string`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Slide {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub group: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub color: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub global_group: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub locked: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub settings: Presence<Lenient<SlideSettings>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub children: Presence<Lenient<Vec<Lenient<String>>>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub notes: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub items: Presence<Lenient<Vec<Lenient<Item>>>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub timeline: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub custom_dynamic_values: Presence<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Ajustes del slide. `resolution` es ancho y alto en píxeles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SlideSettings {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub template: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub background: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub color: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub background_image: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub resolution: Presence<Lenient<Resolution>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Resolución en píxeles. Entera: un `1920` no sale como `1920.0`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub width: Presence<Lenient<u64>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub height: Presence<Lenient<u64>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Ítem de un slide. `volume` y `speed` son ratios (`f64`): un entero en
/// esos campos se reescribe con la grafía de ryu (`1` → `1.0`). Los índices
/// y los timestamps no se tipan así.
///
/// `timerId` (pre 1.5.0) es campo del modelo, no `extra`: sigue en la
/// interfaz de TypeScript.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub lines: Presence<Lenient<Vec<Lenient<Line>>>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub list: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub text_fit: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub auto_font_size: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub style: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub align: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub special_style: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub media: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub cropping: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub timer: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub timer_id: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub clock: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub events: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "type")]
    pub item_type: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub decoration: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub src: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub custom_svg: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub device: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub fit: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub filter: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub flipped: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub flipped_y: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub blend: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub muted: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "loop")]
    pub r#loop: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub volume: Presence<Lenient<f64>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub speed: Presence<Lenient<f64>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub from_time: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub to_time: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub variable: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub web: Presence<Value>,
    #[serde(
        default,
        skip_serializing_if = "Presence::is_absent",
        rename = "qr_code"
    )]
    pub qr_code: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub tracker: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub bindings: Presence<Lenient<Vec<Lenient<String>>>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub actions: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub click_reveal: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub line_reveal: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub chords: Presence<Lenient<ChordStyle>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub scrolling: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub button: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub weather: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub visualizer: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub captions: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub language: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub from_template: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub conditions: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub chart: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub table: Presence<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Estilo de los acordes del ítem (`Item.chords`). No es la lista de
/// [`Chord`] de una línea.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChordStyle {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub enabled: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub color: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub size: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub offset_y: Presence<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Línea de texto. `chords[].pos` es un offset UTF-16.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub align: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub text: Presence<Lenient<Vec<Lenient<TextRun>>>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub chords: Presence<Lenient<Vec<Lenient<Chord>>>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Trozo de texto dentro de una línea. En TypeScript es el elemento de
/// `Line.text`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TextRun {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub value: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub style: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub custom_type: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub source_dynamic_key: Presence<Lenient<String>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Un acorde. En TypeScript la interfaz se llama `Chords` (plural) y es un
/// solo acorde. `pos` cuenta unidades UTF-16 (`encode_utf16().count()`), no
/// `char` ni graphemes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Chord {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub pos: Presence<Lenient<u64>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub key: Presence<Lenient<String>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Layout. `recording` (pre 1.5.7, deprecado) es campo del modelo, no
/// `extra`: sigue en la interfaz de TypeScript.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub notes: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub timeline: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub recording: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub slides: Presence<Lenient<Vec<Lenient<SlideData>>>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Referencia a un slide dentro de un layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SlideData {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub disabled: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub parent: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub children: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub color: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub next_timer: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub transition: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub filter: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub end: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub timer: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub background: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub overlays: Presence<Lenient<Vec<Lenient<String>>>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub effects: Presence<Lenient<Vec<Lenient<String>>>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub audio: Presence<Lenient<Vec<Lenient<String>>>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub mics: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub media_transition: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub remove: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub actions: Presence<Value>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub bindings: Presence<Lenient<Vec<Lenient<String>>>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub break_duration: Presence<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Medio del show (`show.media[id]`). `path` se guarda como vino: no se
/// reescribe a slash ni a la forma canónica.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub path: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub camera_group: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "type")]
    pub media_type: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub video_type: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub muted: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "loop")]
    pub r#loop: Presence<Lenient<bool>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub filters: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub base64: Presence<Lenient<String>>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub cloud: Presence<Lenient<IndexMap<String, Lenient<String>>>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

macro_rules! collect_fields {
    ($ty:ty, $($json:literal => $field:ident),* $(,)?) => {
        impl CollectDiagnostics for $ty {
            fn collect_diagnostics(&self, path: &str, out: &mut Vec<Diagnostic>) {
                $(
                    self.$field.collect_diagnostics(&join(path, $json), out);
                )*
                let _ = &self.extra;
            }
        }
    };
}

collect_fields!(
    Show,
    "name" => name,
    "id" => id,
    "origin" => origin,
    "private" => private,
    "locked" => locked,
    "category" => category,
    "quickAccess" => quick_access,
    "reference" => reference,
    "settings" => settings,
    "timestamps" => timestamps,
    "metadata" => metadata,
    "meta" => meta,
    "slides" => slides,
    "layouts" => layouts,
    "media" => media,
    "midi" => midi,
);
collect_fields!(
    Reference,
    "type" => kind,
    "data" => data,
);
collect_fields!(
    ShowSettings,
    "activeLayout" => active_layout,
    "template" => template,
    "customAction" => custom_action,
    "customFonts" => custom_fonts,
);
collect_fields!(
    CustomFont,
    "type" => kind,
    "name" => name,
    "path" => path,
);
collect_fields!(
    Timestamps,
    "created" => created,
    "modified" => modified,
    "used" => used,
);
collect_fields!(Metadata, "tags" => tags);
collect_fields!(
    Meta,
    "number" => number,
    "title" => title,
    "artist" => artist,
    "author" => author,
    "composer" => composer,
    "publisher" => publisher,
    "copyright" => copyright,
    "CCLI" => ccli,
    "year" => year,
    "key" => key,
);
collect_fields!(
    Slide,
    "id" => id,
    "group" => group,
    "color" => color,
    "globalGroup" => global_group,
    "locked" => locked,
    "settings" => settings,
    "children" => children,
    "notes" => notes,
    "items" => items,
    "timeline" => timeline,
    "customDynamicValues" => custom_dynamic_values,
);
collect_fields!(
    SlideSettings,
    "template" => template,
    "background" => background,
    "color" => color,
    "backgroundImage" => background_image,
    "resolution" => resolution,
);
collect_fields!(Resolution, "width" => width, "height" => height);
collect_fields!(
    Item,
    "id" => id,
    "lines" => lines,
    "list" => list,
    "textFit" => text_fit,
    "autoFontSize" => auto_font_size,
    "style" => style,
    "align" => align,
    "specialStyle" => special_style,
    "media" => media,
    "cropping" => cropping,
    "timer" => timer,
    "timerId" => timer_id,
    "clock" => clock,
    "events" => events,
    "type" => item_type,
    "decoration" => decoration,
    "src" => src,
    "customSvg" => custom_svg,
    "device" => device,
    "fit" => fit,
    "filter" => filter,
    "flipped" => flipped,
    "flippedY" => flipped_y,
    "blend" => blend,
    "muted" => muted,
    "loop" => r#loop,
    "volume" => volume,
    "speed" => speed,
    "fromTime" => from_time,
    "toTime" => to_time,
    "variable" => variable,
    "web" => web,
    "qr_code" => qr_code,
    "tracker" => tracker,
    "bindings" => bindings,
    "actions" => actions,
    "clickReveal" => click_reveal,
    "lineReveal" => line_reveal,
    "chords" => chords,
    "scrolling" => scrolling,
    "button" => button,
    "weather" => weather,
    "visualizer" => visualizer,
    "captions" => captions,
    "language" => language,
    "fromTemplate" => from_template,
    "conditions" => conditions,
    "chart" => chart,
    "table" => table,
);
collect_fields!(
    ChordStyle,
    "enabled" => enabled,
    "color" => color,
    "size" => size,
    "offsetY" => offset_y,
);
collect_fields!(Line, "align" => align, "text" => text, "chords" => chords);
collect_fields!(
    TextRun,
    "value" => value,
    "style" => style,
    "customType" => custom_type,
    "sourceDynamicKey" => source_dynamic_key,
);
collect_fields!(Chord, "id" => id, "pos" => pos, "key" => key);
collect_fields!(
    Layout,
    "id" => id,
    "name" => name,
    "notes" => notes,
    "timeline" => timeline,
    "recording" => recording,
    "slides" => slides,
);
collect_fields!(
    SlideData,
    "id" => id,
    "disabled" => disabled,
    "parent" => parent,
    "children" => children,
    "color" => color,
    "nextTimer" => next_timer,
    "transition" => transition,
    "filter" => filter,
    "end" => end,
    "timer" => timer,
    "background" => background,
    "overlays" => overlays,
    "effects" => effects,
    "audio" => audio,
    "mics" => mics,
    "mediaTransition" => media_transition,
    "remove" => remove,
    "actions" => actions,
    "bindings" => bindings,
    "breakDuration" => break_duration,
);
collect_fields!(
    Media,
    "id" => id,
    "name" => name,
    "path" => path,
    "cameraGroup" => camera_group,
    "type" => media_type,
    "videoType" => video_type,
    "muted" => muted,
    "loop" => r#loop,
    "filters" => filters,
    "base64" => base64,
    "cloud" => cloud,
);
