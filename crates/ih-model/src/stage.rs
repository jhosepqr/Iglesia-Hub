//! `stage.json`: mapa `id → StageLayout` (`src/types/Stage.ts`).
//!
//! No es la ventana de escenario ni el servidor del puerto 5511. Es el
//! documento que electron-store guarda bajo `STAGE`.
//!
//! `lines` es `Line[]` del show. Queda en `Value`.
//! TODO(rust/1-model-show): al rebasear, usar `Line` e `Item` de #6 donde
//! corresponda. El `Lenient` único está decidido en `field.rs`.

use crate::field::{Lenient, Open, OpenAny, OpenList, OpenMap, Presence};
use crate::output::Resolution;
use crate::read::{ParseError, Parsed, read_json, write_json};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Archivo `stage.json`. La clave es el id del layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct StageFile {
    pub layouts: IndexMap<String, Lenient<StageLayout>>,
}

/// Layout de escenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StageLayout {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub disabled: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub password: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub modified: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub settings: Open<StageSettings>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub items: OpenMap<StageItem>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub item_order: OpenList<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Ajustes del layout. `resolution` es ancho y alto, no un bool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StageSettings {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub output: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub background: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub color: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub auto_stretch: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub resolution: Open<Resolution>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub labels: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub label_color: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub show_label_if_empty_slide: Open<bool>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Ítem de escenario. Distinto del `Item` de un slide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StageItem {
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "type")]
    pub kind: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub enabled: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub label: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub conditions: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub style: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub align: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub align_x: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub filter: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub chords: Open<StageChords>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub text_fit: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub button: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub flash: OpenAny,
    /// Puede ser negativo: un slide anterior.
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub slide_offset: Open<i64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub include_media: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub keep_style: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub line_count: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub item_number: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub invert_items: Open<bool>,
    /// `Line[]` del show. TODO(rust/1-model-show): `OpenList<Line>` al rebasear.
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub lines: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub variable: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub device: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub src: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub tracker: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub timer: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub clock: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub current_output: OpenAny,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Estilo de acordes de un ítem de escenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StageChords {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub enabled: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub color: Open<String>,
    /// `number` en TypeScript. `Value` para no escribir `12` como `12.0`.
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub size: OpenAny,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Lee `stage.json`.
pub fn parse_stage(bytes: &[u8]) -> Result<Parsed<StageFile>, ParseError> {
    read_json(bytes)
}

/// Escribe `stage.json` en JSON compacto, sin BOM.
pub fn write_stage(file: &StageFile) -> Result<Vec<u8>, ParseError> {
    write_json(file)
}
