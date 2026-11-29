//! Lectura de la carpeta de datos de FreeShow (GPL-3.0, ChurchApps / Vassbo).
//!
//! Iglesia Hub lee los mismos archivos que FreeShow y en este crate no los
//! escribe: no hay rename, no hay id nuevo y no se borra un temporal.
//!
//! # Layout
//!
//! `open_root` recibe el data path (`getDataFolderRoot` en
//! `src/electron/utils/files.ts`). Las carpetas salen de `dataFolderNames`
//! y los JSON, de `storeFilesData` en `src/electron/data/store.ts`.
//!
//! ```text
//! <data path>/
//!   Shows/*.show
//!   Bibles/*.fsb
//!   Config/
//!     projects.json  settings_synced.json  themes.json
//!     stage.json  overlays.json  templates.json  events.json
//!   settings.json    solo si está en esta raíz (userData == data path)
//!   config.json      igual: flags de arranque, sin secretos
//! ```
//!
//! En una instalación normal `settings.json` y `config.json` viven en
//! `%APPDATA%\FreeShow`, no en Documentos. Este crate abre una sola carpeta:
//! si esos dos archivos están en la raíz, los lee; si no, quedan ausentes.
//! No busca AppData por su cuenta.
//!
//! No se leen `shows.json` (caché), `history.json`, `media.json`,
//! `cache.json`, `cache_sync.json`, `usage.json`, `error_log.json`,
//! `DRIVE_API_KEY.json` ni `ACCESS.json`. Tampoco `Backups`, `Media`,
//! `Online`, `Exports`, `Imports`, `Lessons`, `Planning Center`,
//! `Recordings`, `Audio` ni `Cloud`.
//!
//! # Archivos que se ignoran
//!
//! En `Shows/` entra un archivo regular cuyo nombre termina en `.show`
//! (mayúsculas o minúsculas) y el tallo no está vacío. En `Bibles/`, `.fsb`.
//! El resto no es un error:
//!
//! - ocultos: el nombre empieza con `.` (`.DS_Store`, `.oculto.show`,
//!   `._AppleDouble`). En Windows, también el atributo hidden;
//! - temporales: `~$…`, sufijo `~`, `.tmp-` en el nombre (`Canto.show.tmp-<id>`),
//!   extensión `tmp`, `temp`, `bak`, `swp`, `swo`, `partial` u `orig`;
//! - basura de Windows: `Thumbs.db`, `ehthumbs.db`, `desktop.ini`;
//! - cualquier otra extensión, y un directorio aunque termine en `.show`.
//!
//! Un symlink a un archivo se sigue. Un symlink roto con la extensión
//! correcta queda en la lista, con error de I/O, y la carpeta sigue.
//!
//! FreeShow sí cargaría un `.show` oculto (`readdir` no los saltea). Acá se
//! saltean a propósito, para que la basura del sistema no entre al índice.
//!
//! Los `*.tmp-*` de más de 30 minutos no se borran en este crate. Borrarlos
//! es escritura y queda para el PR de guardado.
//!
//! # Ids y nombres
//!
//! `read_show` busca por el id de la tupla, no por el nombre del archivo.
//! Un id vacío no entra al índice (FreeShow lo reescribiría; acá no).
//! Dos archivos con el mismo id se listan los dos y `read_show` devuelve
//! [`StoreError::DuplicateShowId`]. El disco no se toca.
//!
//! La colisión de *nombres* es otra cosa. La clave es NFC y después
//! `to_lowercase` (el `normalize("NFC").toLowerCase()` de
//! `normalizeFileNameForMatch` en `files.ts`). `A.show` / `a.show` y
//! `Canción.show` en NFC y en NFD caen en la misma clave.
//! [`StoreError::NameCollision`] trae los paths y `open_root` no sigue.
//! No se elige un archivo ni se funden los ids. La clave no se escribe.
//!
//! Un `.show` que FreeShow rescataría (`parseJSON`: clave repetida o el
//! corte en el primer `}}]`) se carga con [`ih_model::parse_show_compat`].
//! El aviso queda en el registro. El archivo original sigue igual.
//!
//! Un archivo que no parsea (show, biblia o JSON de Config) deja su
//! [`FileFailure`] en ese registro. El resto de la carpeta carga.

#![forbid(unsafe_code)]

mod document;
mod error;
mod paths;
mod root;
mod scan;

pub use document::{
    BIBLES_FOLDER, BibleRecord, CONFIG_FOLDER, ConfigFiles, Document, ProjectRef, SHOWS_FOLDER,
    ShowRecord, StartupConfig,
};
pub use error::{DocumentKind, EntryKind, FileFailure, IoFailure, ShowId, StoreError};
pub use root::{DataRoot, open_root};
