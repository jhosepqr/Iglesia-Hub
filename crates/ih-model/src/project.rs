//! `projects.json`, alineado con `src/types/Projects.ts`.
//!
//! El archivo es `{ projects, folders, projectTemplates }`. Para `image`,
//! `video`, `audio`, `pdf` y `ppt`, el `id` del ítem es el path. Se guarda
//! como vino: no se pasa a slash ni a `\\?\`.
//!
//! `timeline` queda en [`crate::JsonValue`]. Los escalares son [`crate::Open`].

use crate::json_value::JsonValue;
use crate::lenient::collect_fields;
use crate::lenient::{Open, OpenAny, OpenList, OpenMap};
use crate::parse::{read_bytes, write_bytes};
use crate::presence::Presence;
use crate::{ParseError, Parsed};
use indexmap::IndexMap;
use serde::Serialize;

/// Archivo `Config/projects.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFile {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub projects: OpenMap<Project>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub folders: OpenMap<Folder>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub project_templates: OpenMap<Project>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Proyecto. `created` es un entero de `Date.now()`, no un `f64`.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub deleted: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    /// Notas de antes de v0.6.1.
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub notes: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub created: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub modified: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub used: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub parent: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub shows: OpenList<ProjectItem>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub timeline: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub archived: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub sections_collapsed: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub sections_locked: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub source_path: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub origin: Open<String>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Ítem de la lista del proyecto. `type` es el `ShowType` de `Show.ts`,
/// guardado como string para que un tipo nuevo no tire el archivo.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProjectItem {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub index: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "type")]
    pub kind: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub data: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub layout: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub layout_info: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub muted: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "loop")]
    pub r#loop: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub filter: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub notes: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub color: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub icon: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub schedule_length: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub provider_item_id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub played: Open<bool>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Carpeta de proyectos.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub deleted: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub created: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub modified: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub parent: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "type")]
    pub kind: Open<String>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Lee `projects.json`.
pub fn parse_projects(bytes: &[u8]) -> Result<Parsed<ProjectFile>, ParseError> {
    read_bytes(bytes)
}

/// Escribe `projects.json` en JSON compacto, sin BOM.
pub fn write_projects(file: &ProjectFile) -> Result<Vec<u8>, ParseError> {
    write_bytes(file)
}

collect_fields!(
    ProjectFile,
    "projects" => projects,
    "folders" => folders,
    "projectTemplates" => project_templates,
);

collect_fields!(
    Project,
    "id" => id,
    "deleted" => deleted,
    "name" => name,
    "notes" => notes,
    "created" => created,
    "modified" => modified,
    "used" => used,
    "parent" => parent,
    "shows" => shows,
    "timeline" => timeline,
    "archived" => archived,
    "sectionsCollapsed" => sections_collapsed,
    "sectionsLocked" => sections_locked,
    "sourcePath" => source_path,
    "origin" => origin,
);

collect_fields!(
    ProjectItem,
    "id" => id,
    "index" => index,
    "name" => name,
    "type" => kind,
    "data" => data,
    "layout" => layout,
    "layoutInfo" => layout_info,
    "muted" => muted,
    "loop" => r#loop,
    "filter" => filter,
    "notes" => notes,
    "color" => color,
    "icon" => icon,
    "scheduleLength" => schedule_length,
    "providerItemId" => provider_item_id,
    "played" => played,
);

collect_fields!(
    Folder,
    "id" => id,
    "deleted" => deleted,
    "name" => name,
    "created" => created,
    "modified" => modified,
    "parent" => parent,
    "type" => kind,
);
