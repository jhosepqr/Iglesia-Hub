//! Registros de una lectura. El archivo en disco no se reescribe.

use crate::error::FileFailure;
use camino::{Utf8Path, Utf8PathBuf};
use ih_model::{
    BibleFile, CompatWarning, Diagnostic, EventFile, OverlayFile, Project, ProjectFile, ShowFile,
    StageFile, SyncedSettings, TemplateFile, ThemeFile,
};

/// Carpeta de shows. El nombre es el de `dataFolderNames.shows`.
pub const SHOWS_FOLDER: &str = "Shows";
/// Carpeta de biblias. El nombre es el de `dataFolderNames.scriptures`.
pub const BIBLES_FOLDER: &str = "Bibles";
/// JSON portable. El nombre es el de `dataFolderNames.userData`.
pub const CONFIG_FOLDER: &str = "Config";

/// Un JSON opcional. Ausente no es un error: FreeShow lo crea al guardar.
#[derive(Debug)]
pub enum Document<T> {
    Missing,
    Loaded {
        path: Utf8PathBuf,
        value: T,
        diagnostics: Vec<Diagnostic>,
    },
    Failed {
        path: Utf8PathBuf,
        failure: FileFailure,
    },
}

impl<T> Document<T> {
    #[must_use]
    pub fn value(&self) -> Option<&T> {
        match self {
            Self::Loaded { value, .. } => Some(value),
            Self::Missing | Self::Failed { .. } => None,
        }
    }

    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        match self {
            Self::Loaded { diagnostics, .. } => diagnostics,
            Self::Missing | Self::Failed { .. } => &[],
        }
    }

    #[must_use]
    pub fn failure(&self) -> Option<&FileFailure> {
        match self {
            Self::Failed { failure, .. } => Some(failure),
            Self::Missing | Self::Loaded { .. } => None,
        }
    }

    #[must_use]
    pub fn path(&self) -> Option<&Utf8Path> {
        match self {
            Self::Loaded { path, .. } | Self::Failed { path, .. } => Some(path),
            Self::Missing => None,
        }
    }

    #[must_use]
    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }
}

/// Un `.show` del índice. No trae el árbol: eso lo arma [`crate::DataRoot::load_show`].
///
/// `same_id` son todos los paths con ese id, este incluido. Vacío si el id
/// es único o si el archivo no tiene id.
///
/// Si la extensión no es `.show` en minúsculas y abrir `<tallo>.show` no es
/// este archivo, no hay id y hay un [`ih_model::DiagnosticKind::ShowCase`].
/// El archivo igual está en la lista. `load_show` no lo abre:
/// `loadShowsCache` (`files.ts:1229`) y `loadShowsAsync` (`files.ts:1311`)
/// tampoco. `loadShows` (`files.ts:1078-1087`) sí leería el nombre original;
/// no es el camino de carga normal. Un BOM UTF-8 tampoco tiene id:
/// `parseJSON` (`files.ts:1377`) lo rechaza, y queda un
/// [`ih_model::DiagnosticKind::LeadingBom`]. `load_show` no lo abre.
#[derive(Debug)]
pub struct ShowRecord {
    pub id: Option<crate::ShowId>,
    /// `name` del JSON, o el tallo del archivo si el JSON no trae un string.
    pub name: Option<String>,
    pub file_name: String,
    pub path: Utf8PathBuf,
    pub diagnostics: Vec<Diagnostic>,
    pub error: Option<FileFailure>,
    pub same_id: Vec<Utf8PathBuf>,
}

/// El `.show` completo, parseado al pedirlo.
#[derive(Debug)]
pub struct LoadedShow {
    pub file: ShowFile,
    /// Rescate de `parse_show_compat`. `None` si el JSON estricto alcanzó.
    pub compat: Option<CompatWarning>,
}

/// Un `.fsb` del índice. Misma idea que [`ShowRecord`]. El árbol lo arma
/// [`crate::DataRoot::load_bible`].
///
/// Si la extensión no es `.fsb` en minúsculas y abrir `<tallo>.fsb` no es
/// este archivo, no hay id y hay un
/// [`ih_model::DiagnosticKind::ScriptureCase`]. El archivo igual está en
/// la lista. `load_bible` no lo abre: `loadScripture` tampoco.
/// Un BOM UTF-8 sigue el mismo corte: `loadScripture` usa `loadFile`,
/// que llama a `parseJSON` (`files.ts:1377`).
#[derive(Debug)]
pub struct BibleRecord {
    /// Id de la tupla. Un objeto suelto no trae id de archivo.
    pub id: Option<String>,
    pub name: Option<String>,
    pub file_name: String,
    pub path: Utf8PathBuf,
    pub diagnostics: Vec<Diagnostic>,
    pub error: Option<FileFailure>,
    pub same_id: Vec<Utf8PathBuf>,
}

/// El `.fsb` completo, parseado al pedirlo.
#[derive(Debug)]
pub struct LoadedBible {
    pub file: BibleFile,
    pub diagnostics: Vec<Diagnostic>,
}

/// `config.json`: flags de arranque. Los secretos de ChurchApps no se copian.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupConfig {
    pub loaded: Option<bool>,
    pub maximized: Option<bool>,
    /// El string tal cual está en el JSON. No se pasa a slash ni a `\\?\`.
    pub data_path: Option<String>,
    pub disable_hardware_acceleration: Option<bool>,
    pub graphics_device: Option<String>,
}

/// JSON portable de `Config/`. Cada uno carga o falla por su cuenta.
#[derive(Debug)]
pub struct ConfigFiles {
    pub projects: Document<ProjectFile>,
    pub synced_settings: Document<SyncedSettings>,
    pub themes: Document<ThemeFile>,
    pub stage: Document<StageFile>,
    pub overlays: Document<OverlayFile>,
    pub templates: Document<TemplateFile>,
    pub events: Document<EventFile>,
}

impl ConfigFiles {
    pub(crate) fn all_missing() -> Self {
        Self {
            projects: Document::Missing,
            synced_settings: Document::Missing,
            themes: Document::Missing,
            stage: Document::Missing,
            overlays: Document::Missing,
            templates: Document::Missing,
            events: Document::Missing,
        }
    }
}

/// Un proyecto dentro de `projects.json`. `id` es la clave del mapa.
#[derive(Debug)]
pub struct ProjectRef<'a> {
    pub id: &'a str,
    pub name: Option<&'a str>,
    pub project: &'a Project,
}
