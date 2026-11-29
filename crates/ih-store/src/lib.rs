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
//! # Qué archivos entran
//!
//! `loadShows` y `loadShowsAsync` en `src/electron/utils/files.ts` listan con
//! `readFolder` (`fs.readdirSync` / `fs.readdir`: no saltea ocultos ni el
//! atributo hidden) y se quedan con
//! `name.toLowerCase().endsWith(".show")` y un tallo no vacío
//! (`name.slice(0, -5)`). Entra `.oculto.show` y `~$Canto.show`. No entra un
//! nombre que no termina en `.show`: `notas.txt`, `Thumbs.db`,
//! `desktop.ini`, `.DS_Store`, `Canto.show.tmp-<id>`, `Canto.show~`,
//! `Canto.tmp`. El archivo que se llama exactamente `.show` tampoco: el
//! tallo queda vacío.
//!
//! Un directorio cuyo nombre termina en `.show` no es un show. `readFile` en
//! el mismo archivo devuelve `""` cuando `lstat` dice que es un directorio,
//! y `loadShows` no lo agrega.
//!
//! `readBiblesFolder` en `src/electron/IPC/responsesMain.ts` usa el mismo
//! `readFolder` y le saca el sufijo `.fsb`. Acá se indexa el archivo cuyo
//! nombre termina en `.fsb` (mayúsculas o minúsculas), que es el que después
//! se abre como biblia (`name + ".fsb"`).
//!
//! Un symlink a un archivo se sigue. Un symlink roto con la extensión
//! correcta queda en la lista, con error de I/O, y la carpeta sigue.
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
//! La colisión de *nombres de archivo* no corta `open_root`. La clave es NFC
//! y después `to_lowercase` (el `normalize("NFC").toLowerCase()` de
//! `normalizeFileNameForMatch` en `files.ts`). `A.show` / `a.show` y
//! `Canción.show` en NFC y en NFD caen en la misma clave. Los dos quedan
//! listados, cada uno con un [`ih_model::DiagnosticKind::NameCollision`].
//! [`DataRoot::shows_named`] y [`DataRoot::bibles_named`] devuelven
//! [`StoreError::AmbiguousName`] con los paths. No se elige un archivo ni se
//! funden los ids. La clave no se escribe. Dos archivos con tallos distintos
//! y el mismo `name` de JSON no son esta colisión: la búsqueda los devuelve
//! a los dos.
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
