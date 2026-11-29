//! `overlays.json`: mapa `id → Overlay` (`src/types/Show.ts`).
//!
//! `items` es `Item[]` del show y queda en [`crate::JsonValue`]. Los
//! escalares son [`crate::Open`].

use crate::json_value::JsonValue;
use crate::lenient::collect_fields;
use crate::lenient::{Lenient, Open, OpenAny};
use crate::parse::{read_bytes, write_bytes};
use crate::presence::Presence;
use crate::{ParseError, Parsed};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Archivo `overlays.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct OverlayFile {
    pub overlays: IndexMap<String, Lenient<Overlay>>,
}

/// Overlay. `color` y `category` son `null | string`.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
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
    pub extra: IndexMap<String, JsonValue>,
}

impl crate::diag::CollectDiagnostics for OverlayFile {
    fn collect_diagnostics(&self, path: &str, out: &mut Vec<crate::diag::Diagnostic>) {
        self.overlays.collect_diagnostics(path, out);
    }
}

/// Lee `overlays.json`.
pub fn parse_overlays(bytes: &[u8]) -> Result<Parsed<OverlayFile>, ParseError> {
    read_bytes(bytes)
}

/// Escribe `overlays.json` en JSON compacto, sin BOM.
pub fn write_overlays(file: &OverlayFile) -> Result<Vec<u8>, ParseError> {
    write_bytes(file)
}

collect_fields!(
    Overlay,
    "isDefault" => is_default,
    "name" => name,
    "color" => color,
    "category" => category,
    "modified" => modified,
    "items" => items,
    "locked" => locked,
    "actions" => actions,
    "placeUnderSlide" => place_under_slide,
    "displayDuration" => display_duration,
);
