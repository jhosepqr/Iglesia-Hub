//! Errores de la carpeta. Un archivo corrupto no usa [`StoreError`]:
//! queda en el registro, con [`FileFailure`], y el resto carga.

use camino::Utf8PathBuf;
use ih_model::ParseError;
use std::fmt;
use std::io::ErrorKind;
use std::path::PathBuf;
use thiserror::Error;

/// Id de un `.show`: el primer elemento de la tupla. Un string vacío no es id.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShowId(String);

impl ShowId {
    /// `None` si `id` está vacío.
    #[must_use]
    pub fn new(id: impl AsRef<str>) -> Option<Self> {
        let id = id.as_ref();
        if id.is_empty() {
            None
        } else {
            Some(Self(id.to_owned()))
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ShowId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for ShowId {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// Colección de archivos sueltos. La colisión de nombres dice cuál es.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Show,
    Bible,
}

impl fmt::Display for EntryKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Show => "Shows",
            Self::Bible => "Bibles",
        })
    }
}

/// JSON de la carpeta que no es un `.show` ni un `.fsb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    Projects,
    SyncedSettings,
    Themes,
    Stage,
    Overlays,
    Templates,
    Events,
    Settings,
    Startup,
}

impl DocumentKind {
    #[must_use]
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Projects => "projects.json",
            Self::SyncedSettings => "settings_synced.json",
            Self::Themes => "themes.json",
            Self::Stage => "stage.json",
            Self::Overlays => "overlays.json",
            Self::Templates => "templates.json",
            Self::Events => "events.json",
            Self::Settings => "settings.json",
            Self::Startup => "config.json",
        }
    }
}

impl fmt::Display for DocumentKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.file_name())
    }
}

/// I/O guardado para devolverlo después, sin retener el `io::Error`.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct IoFailure {
    pub kind: ErrorKind,
    pub message: String,
}

impl IoFailure {
    pub(crate) fn new(error: &std::io::Error) -> Self {
        Self {
            kind: error.kind(),
            message: error.to_string(),
        }
    }

    pub(crate) fn message(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// Por qué un archivo no quedó tipado. El resto de la carpeta igual cargó.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FileFailure {
    #[error(transparent)]
    Parse(ParseError),
    #[error(transparent)]
    Io(IoFailure),
    /// `metadata().len()` o la lectura pasaron [`crate::MAX_DOCUMENT_BYTES`].
    /// FreeShow no tiene este tope.
    #[error("el archivo pesa {len} bytes y el tope es {limit}")]
    TooLarge { len: u64, limit: u64 },
}

impl FileFailure {
    pub(crate) fn io(error: &std::io::Error) -> Self {
        Self::Io(IoFailure::new(error))
    }
}

/// Fallo de la carpeta entera, o de una búsqueda que no puede elegir.
///
/// Un `.show` ilegible no es esto: está en [`crate::ShowRecord::error`].
#[derive(Debug, Error)]
pub enum StoreError {
    /// La raíz no existe. No se crea.
    #[error("la carpeta de datos no existe: {path}")]
    NotFound { path: Utf8PathBuf },

    /// La raíz existe y no es una carpeta. `Shows`, `Bibles` o `Config`
    /// en ese estado no son este error: la sección queda vacía y
    /// [`crate::DataRoot::diagnostics`] trae el path.
    #[error("no es una carpeta: {path}")]
    NotADirectory { path: Utf8PathBuf },

    /// Win32 devolvió un nombre que no es UTF-8. No se usa `to_string_lossy`.
    #[error("el path no es UTF-8: {}", path.display())]
    PathNotUtf8 { path: PathBuf },

    /// `metadata` de la raíz falló, o no se pudo resolver el path. No poder
    /// listar una raíz que sí existe y es carpeta no es este error:
    /// `open_root` devuelve `Ok` y [`crate::DataRoot::diagnostics`] trae
    /// la raíz. Una sección que no se puede listar tampoco: queda vacía y
    /// el fallo está en ese mismo slice.
    #[error("no se pudo leer {path}")]
    Io {
        path: Utf8PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// La búsqueda por nombre cayó en más de un archivo con la misma clave
    /// NFC + minúsculas. Solo aplica a `shows_named` y `bibles_named`.
    /// `read_show` y `read_bible` siguen por id: la UI usa el id, nunca el
    /// nombre. La carpeta igual abrió y los archivos están en la lista, cada
    /// uno con un [`ih_model::DiagnosticKind::NameCollision`].
    #[error("el nombre {name} es ambiguo en {kind}")]
    AmbiguousName {
        kind: EntryKind,
        name: String,
        paths: Vec<Utf8PathBuf>,
    },

    #[error("no está el show {id}")]
    ShowNotFound { id: ShowId },

    /// El mismo id en más de un `.show`. Los archivos quedan como estaban.
    #[error("hay más de un show con el id {id}")]
    DuplicateShowId { id: ShowId, paths: Vec<Utf8PathBuf> },

    /// `load_show` no pudo parsear el archivo. El índice igual lo lista.
    #[error("no se pudo cargar el show {id}")]
    ShowLoad {
        id: ShowId,
        #[source]
        failure: FileFailure,
    },

    #[error("no está la biblia {id}")]
    BibleNotFound { id: String },

    #[error("hay más de una biblia con el id {id}")]
    DuplicateBibleId { id: String, paths: Vec<Utf8PathBuf> },

    /// `load_bible` no pudo parsear el archivo. El índice igual lo lista.
    #[error("no se pudo cargar la biblia {id}")]
    BibleLoad {
        id: String,
        #[source]
        failure: FileFailure,
    },

    /// El archivo cambió entre `open_root` y `load_*`: el id de la tupla ya
    /// no es el que se pidió. La UI tiene que volver a indexar. Un objeto
    /// suelto, sin id de tupla, deja `found` vacío.
    #[error("el archivo {path} ya no tiene el id {expected}; ahora es {found}")]
    Stale {
        expected: String,
        found: String,
        path: Utf8PathBuf,
    },

    #[error("no está el proyecto {id}")]
    ProjectNotFound { id: String },

    /// La clave está, pero el valor no es un proyecto, o `projects` no es un mapa.
    #[error("el proyecto {id} no tiene forma de proyecto")]
    ProjectShape { id: String, path: Utf8PathBuf },

    /// El JSON de ese documento no se pudo leer. Los otros documentos siguen.
    #[error("no se pudo leer {kind} en {path}")]
    Unreadable {
        kind: DocumentKind,
        path: Utf8PathBuf,
        #[source]
        failure: FileFailure,
    },
}
