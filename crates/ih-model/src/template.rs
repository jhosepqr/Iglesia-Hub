//! `templates.json`: mapa `id → Template` (`src/types/Show.ts`).
//!
//! `items` es `Item[]` del show y queda en `Value`.
//! `maxLinesPerSlide` y `breakLongLines` son `number | string`: van en `Value`
//! para no elegir un tipo y ponerle `.0` a un entero.
//! TODO(rust/1-model-show): `Item` de #6 al rebasear. El `Lenient` único
//! está decidido en `field.rs`.

use crate::field::{Lenient, Open, OpenAny, OpenList, Presence};
use crate::output::Resolution;
use crate::read::{ParseError, Parsed, read_json, write_json};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Archivo `templates.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct TemplateFile {
    pub templates: IndexMap<String, Lenient<Template>>,
}

/// Plantilla de slide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Template {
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
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub settings: Open<TemplateSettings>,
    /// TODO(rust/1-model-show): `OpenList<Item>` cuando #6 esté en la base.
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub items: OpenAny,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Ajustes de la plantilla.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TemplateSettings {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub mode: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub resolution: Open<Resolution>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub background_color: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub background_path: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub overlay_id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub first_slide_template: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub create_first_slide: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub max_lines_per_slide: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub break_long_lines: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub actions: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub style_overrides: OpenList<TemplateStyleOverride>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Regla que pisa el estilo de una plantilla.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TemplateStyleOverride {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub pattern: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub global_regex: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub template_id: Open<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Lee `templates.json`.
pub fn parse_templates(bytes: &[u8]) -> Result<Parsed<TemplateFile>, ParseError> {
    read_json(bytes)
}

/// Escribe `templates.json` en JSON compacto, sin BOM.
pub fn write_templates(file: &TemplateFile) -> Result<Vec<u8>, ParseError> {
    write_json(file)
}
