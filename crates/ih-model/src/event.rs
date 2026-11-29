//! `events.json`: mapa `id → Event` (`src/types/Calendar.ts`).
//!
//! No es el undo. El historial (`history.json`) no es golden de esta etapa.
//! TODO(rust/1-model-show): escalares en el `Lenient` único de #6. Ver
//! `field.rs`.

use crate::field::{Lenient, Open, OpenAny, Presence};
use crate::read::{ParseError, Parsed, read_json, write_json};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Archivo `events.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct EventFile {
    pub events: IndexMap<String, Lenient<Event>>,
}

/// Evento de calendario. `type` queda en string (`event`, `action`, `show`,
/// `timer`, o uno que esta versión no nombre).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "type")]
    pub kind: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub color: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub notes: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub location: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub action: OpenAny,
    /// Show asociado, formato de hasta 1.1.7.
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub show: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub iso_from: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub iso_to: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub from_time: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub to_time: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub from: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub to: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub time: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub repeat: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub repeat_data: Open<RepeatData>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub group: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub origin: Open<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Repetición. `count` es un entero.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RepeatData {
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "type")]
    pub kind: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub weekday: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub ending: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub count: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub ending_date: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub after_repeats: Open<u64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Lee `events.json`.
pub fn parse_events(bytes: &[u8]) -> Result<Parsed<EventFile>, ParseError> {
    read_json(bytes)
}

/// Escribe `events.json` en JSON compacto, sin BOM.
pub fn write_events(file: &EventFile) -> Result<Vec<u8>, ParseError> {
    write_json(file)
}
