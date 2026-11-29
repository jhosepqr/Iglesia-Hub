//! `events.json`: mapa `id → Event` (`src/types/Calendar.ts`).
//!
//! No es el undo. El historial (`history.json`) no es golden de esta etapa.
//! Los escalares son [`crate::Open`].

use crate::json_value::JsonValue;
use crate::lenient::collect_fields;
use crate::lenient::{Lenient, Open, OpenAny};
use crate::parse::{read_bytes, write_bytes};
use crate::presence::Presence;
use crate::{ParseError, Parsed};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Archivo `events.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct EventFile {
    pub events: IndexMap<String, Lenient<Event>>,
}

/// Evento de calendario. `type` queda en string (`event`, `action`, `show`,
/// `timer`, o uno que esta versión no nombre).
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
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
    pub extra: IndexMap<String, JsonValue>,
}

/// Repetición. `count` es un entero.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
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
    pub extra: IndexMap<String, JsonValue>,
}

impl crate::diag::CollectDiagnostics for EventFile {
    fn collect_diagnostics(&self, path: &str, out: &mut Vec<crate::diag::Diagnostic>) {
        self.events.collect_diagnostics(path, out);
    }
}

/// Lee `events.json`.
pub fn parse_events(bytes: &[u8]) -> Result<Parsed<EventFile>, ParseError> {
    read_bytes(bytes)
}

/// Escribe `events.json` en JSON compacto, sin BOM.
pub fn write_events(file: &EventFile) -> Result<Vec<u8>, ParseError> {
    write_bytes(file)
}

collect_fields!(
    Event,
    "id" => id,
    "type" => kind,
    "name" => name,
    "color" => color,
    "notes" => notes,
    "location" => location,
    "action" => action,
    "show" => show,
    "isoFrom" => iso_from,
    "isoTo" => iso_to,
    "fromTime" => from_time,
    "toTime" => to_time,
    "from" => from,
    "to" => to,
    "time" => time,
    "repeat" => repeat,
    "repeatData" => repeat_data,
    "group" => group,
    "origin" => origin,
);

collect_fields!(
    RepeatData,
    "type" => kind,
    "weekday" => weekday,
    "ending" => ending,
    "count" => count,
    "endingDate" => ending_date,
    "afterRepeats" => after_repeats,
);
