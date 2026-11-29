//! `overlays.json`: mapa `id → Overlay` (`src/types/Show.ts`).
//!
//! `items` es `Item[]` del show. Queda en `Value` para no copiar ese modelo.
//! TODO(rust/1-model-show): al rebasear, `OpenList<Item>` con el `Item` de #6.
//! Los escalares usan el `Lenient` único de `field.rs`.

use crate::field::{Lenient, Open, OpenAny, Presence};
use crate::read::{ParseError, Parsed, read_json, write_json};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Archivo `overlays.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct OverlayFile {
    pub overlays: IndexMap<String, Lenient<Overlay>>,
}

/// Overlay. `color` y `category` son `null | string`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Overlay {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub is_default: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub color: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub category: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub modified: Open<u64>,
    /// TODO(rust/1-model-show): `OpenList<Item>` cuando #6 esté en la base.
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub items: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub locked: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub actions: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub place_under_slide: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub display_duration: Open<u64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Lee `overlays.json`.
pub fn parse_overlays(bytes: &[u8]) -> Result<Parsed<OverlayFile>, ParseError> {
    read_json(bytes)
}

/// Escribe `overlays.json` en JSON compacto, sin BOM.
pub fn write_overlays(file: &OverlayFile) -> Result<Vec<u8>, ParseError> {
    write_json(file)
}
