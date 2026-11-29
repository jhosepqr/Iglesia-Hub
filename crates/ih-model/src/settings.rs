//! `settings.json`, `settings_synced.json` y `themes.json`.
//!
//! Las claves son las de `SaveListSettings` y `SaveListSyncedSettings` en
//! `src/types/Save.ts`, más `Themes` de `src/types/Settings.ts`. Lo que no
//! está nombrado vuelve en `extra`. Un `false`, un `0` o un `{}` que estaban
//! en el archivo siguen estando.
//!
//! `outputs` es el dato de la salida ([`crate::Output`]), no la ventana.
//! TODO(rust/1-model-show): los escalares [`crate::Open`] usan el `Lenient`
//! único de #6. La ruta de structs de `field.rs` se suma ahí, no se tira.

use crate::field::{Lenient, Open, OpenAny, OpenMap, Presence};
use crate::output::Output;
use crate::read::{ParseError, Parsed, read_json, write_json};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// `settings.json` (userData, no viaja en el zip portable).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub initialized: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub out_locked: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub outputs: OpenMap<Output>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub sorted: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub opened_folders: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub active_project: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub alert_updates: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub auto_output: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub autosave: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub time_format: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub ports: Open<Ports>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub disabled_servers: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub server_data: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub max_connections: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub media_folders: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub audio_folders: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub resized: Open<ResizedPanels>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub slides_options: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub media_options: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub drawer_tabs_data: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub drawer: Open<Drawer>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub language: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub custom_fonts: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub labels_disabled: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub group_numbers: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub full_colors: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub format_new_show: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub locked_overlays: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub active_scenes: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub split_lines: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub theme: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub transition_data: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub audio_routing: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub audio_channels_data: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub cloud_sync_data: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub drive_data: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub calendar_add_show: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub metronome: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub audio_effects: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub audio_effect_presets: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub effects_library: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub special: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub timeline: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub timecode: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub content_provider_data: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub obs_data: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub ai: OpenAny,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Puertos de los servidores. `remote` y `stage` son enteros (5510, 5511).
/// Un puerto que esta versión no nombre queda en `extra`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Ports {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub remote: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub stage: Open<u64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Anchos de paneles, en píxeles enteros.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ResizedPanels {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub left_panel: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub right_panel: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub left_panel_drawer: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub right_panel_drawer: Open<u64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Cajón inferior. `stored` puede ser `null`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Drawer {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub height: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub stored: OpenAny,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `settings_synced.json` (portable, va en el zip).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncedSettings {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub categories: OpenMap<Category>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub draw_settings: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub overlay_categories: OpenMap<Category>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub template_categories: OpenMap<Category>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub styles: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub profiles: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub timers: OpenMap<Timer>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub variables: OpenMap<Variable>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub scenes: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub interactions: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub audio_streams: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub audio_playlists: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub scriptures: OpenMap<Scripture>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub scripture_settings: Open<ScriptureSettings>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub groups: OpenMap<Group>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub midi_in: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub emitters: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub player_videos: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub video_markers: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub calendars: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub media_tags: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub player_tags: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub action_tags: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub variable_tags: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub timer_tags: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub customized_icons: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub global_tags: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub global_regexes: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub custom_metadata: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub effects: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub deleted_defaults: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub synced_outputs: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub provider_item_links: OpenAny,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Categoría de show, overlay o template.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub icon: Open<String>,
    #[serde(
        default,
        skip_serializing_if = "Presence::is_absent",
        rename = "default"
    )]
    pub is_default: Open<bool>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Grupo de slides (verso, estribillo, …). `defaultGroups` en `defaults.ts`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub color: Open<String>,
    #[serde(
        default,
        skip_serializing_if = "Presence::is_absent",
        rename = "default"
    )]
    pub is_default: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub template: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub shortcut: Open<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Entrada del índice de biblias. Una marcada `api` no tiene `.fsb`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Scripture {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub api: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub copyright: Open<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Cómo se parte la escritura en slides. Los toggles que no están acá
/// vuelven en `extra` (`redJesus`, `smartSplit`, …).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScriptureSettings {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub template: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub verses_per_slide: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub verse_numbers: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub show_version: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub show_verse: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub reference_divider: Open<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Timer. `start` y `end` son segundos enteros (`0` sigue siendo `0`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Timer {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "type")]
    pub kind: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub view_type: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub circle_mask: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub show_hours: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub start: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub end: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub start_dynamic: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub end_dynamic: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub event: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub time: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub pco: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub warn: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub warn_offset: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub warn_color: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub warn_flash: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub overflow: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub overflow_color: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub overflow_flash: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub tags: OpenAny,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Variable. Los números (`number`, `step`, …) van en `Value` para no
/// escribir `1` como `1.0`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Variable {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "type")]
    pub kind: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub tags: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub number: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub step: OpenAny,
    #[serde(
        default,
        skip_serializing_if = "Presence::is_absent",
        rename = "default"
    )]
    pub default_number: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub min_value: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub max_value: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub animate: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub animate_towards_result: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub animation_duration: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub each_number_once: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub sets: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub set_name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub set_log: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub text: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub enabled: Open<bool>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `themes.json`: mapa `id → Theme`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct ThemeFile {
    pub themes: IndexMap<String, Lenient<Theme>>,
}

/// Tema. `colors` admite `null` por clave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(
        default,
        skip_serializing_if = "Presence::is_absent",
        rename = "default"
    )]
    pub is_default: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub font: Open<ThemeFont>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub colors: OpenMap<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub border: OpenAny,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Fuente del tema. `size` es un string (`"80px"`), no un número.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ThemeFont {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub family: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub size: Open<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Lee `settings.json`.
pub fn parse_settings(bytes: &[u8]) -> Result<Parsed<Settings>, ParseError> {
    read_json(bytes)
}

/// Escribe `settings.json` en JSON compacto, sin BOM.
pub fn write_settings(settings: &Settings) -> Result<Vec<u8>, ParseError> {
    write_json(settings)
}

/// Lee `settings_synced.json`.
pub fn parse_synced_settings(bytes: &[u8]) -> Result<Parsed<SyncedSettings>, ParseError> {
    read_json(bytes)
}

/// Escribe `settings_synced.json` en JSON compacto, sin BOM.
pub fn write_synced_settings(settings: &SyncedSettings) -> Result<Vec<u8>, ParseError> {
    write_json(settings)
}

/// Lee `themes.json`.
pub fn parse_themes(bytes: &[u8]) -> Result<Parsed<ThemeFile>, ParseError> {
    read_json(bytes)
}

/// Escribe `themes.json` en JSON compacto, sin BOM.
pub fn write_themes(file: &ThemeFile) -> Result<Vec<u8>, ParseError> {
    write_json(file)
}
