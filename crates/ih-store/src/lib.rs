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
//! Shows. `name.toLowerCase().endsWith(".show")` está en
//! `src/electron/utils/files.ts:1081`, `:1211` y `:1271` (`main`):
//! `bundleMediaFiles`, `loadShows` y `loadShowsAsync`. Listan con
//! `readFolder` (`fs.readdirSync` / `fs.readdir`: no saltea ocultos ni el
//! atributo hidden) y descartan el tallo vacío (`slice(0, -5)`). Entra
//! `.oculto.show` y `~$Canto.show`. No entra un nombre que no termina en
//! `.show`: `notas.txt`, `Thumbs.db`, `desktop.ini`, `.DS_Store`,
//! `Canto.show.tmp-<id>`, `Canto.show~`, `Canto.tmp`. El archivo que se
//! llama exactamente `.show` tampoco.
//!
//! Legible es otra cosa. `loadShowsCache` (`files.ts:1209-1229`) y
//! `loadShowsAsync` (`files.ts:1269-1311`) hacen `slice(0, -5)` y reabren
//! `` `${name}.show` `` con la extensión en minúsculas (`files.ts:1229` y
//! `:1311`). En un sistema de archivos sensible a mayúsculas, `Canto.SHOW`
//! aparece y no carga. En Windows y en macOS, abrir `<tallo>.show` es el
//! mismo archivo y sí carga. `loadShows` (`files.ts:1078-1087`) lee el
//! `fileName` original, así que ahí un `.SHOW` sí cargaría: es la única
//! excepción, y no es el camino de carga normal (el cache y el async).
//! Seguimos a esos dos. Un `*.SHOW` o `*.Show` que no abre como
//! `<tallo>.show` queda listado, con [`ih_model::DiagnosticKind::ShowCase`],
//! sin parsear y sin id. [`DataRoot::load_show`] no lo abre. Cuando sí es
//! el path en minúsculas, el id sale del JSON de la tupla (`files.ts:1235`).
//!
//! Un `.show` con BOM UTF-8 tampoco carga. `readFile` (`files.ts:49-58`)
//! deja `\uFEFF` adelante y `parseJSON` (`files.ts:1377`) lo rechaza; el
//! rescate `slice(0, indexOf("}}]") + 3)` no lo saca. El archivo queda
//! listado, con [`ih_model::DiagnosticKind::LeadingBom`], sin id.
//! [`DataRoot::load_show`] no lo abre. `ih-model` quita el BOM al parsear;
//! este crate no usa ese atajo.
//!
//! Un directorio cuyo nombre termina en `.show` no es un show. `readFile` en
//! el mismo archivo devuelve `""` cuando `lstat` dice que es un directorio,
//! y `loadShows` no lo agrega.
//!
//! Biblias. `readBiblesFolder` (`src/electron/IPC/responsesMain.ts:338-345`,
//! `main`) lista todo lo que devuelve `readFolder` y solo le saca
//! `/\.fsb$/i` al nombre. `loadScripture` (`responsesMain.ts:311-319`) abre
//! `path.join(bibleFolder, msg.name + ".fsb")`: la extensión es `.fsb` en
//! minúsculas, literal. En un sistema de archivos sensible a mayúsculas,
//! `Libro.FSB` aparece en la lista y no carga. En Windows y en macOS, abrir
//! `<tallo>.fsb` es el mismo archivo y sí carga.
//!
//! Acá una biblia entra al índice si el nombre termina en `.fsb` sin importar
//! mayúsculas y el tallo no está vacío. Es legible si abrir `<tallo>.fsb`
//! es ese archivo en este sistema de archivos. `Libro.FSB` y `Libro.Fsb`
//! que no abren así quedan listados, con
//! [`ih_model::DiagnosticKind::ScriptureCase`], sin parsear y sin id: no se
//! ocultan y no tiran la carpeta. Un `.fsb` con BOM UTF-8 sigue el mismo
//! corte: `loadScripture` abre el archivo con `loadFile` (`files.ts:447-459`),
//! que llama a `parseJSON`. Queda listado, con
//! [`ih_model::DiagnosticKind::LeadingBom`], sin id, y
//! [`DataRoot::load_bible`] no lo abre. Un archivo sin sufijo `.fsb` (`notas.txt`)
//! no se indexa. `readBiblesFolder` sí lo devolvería; es una divergencia
//! deliberada con `responsesMain.ts:338-345`, porque `loadScripture` nunca
//! lo abre.
//!
//! Un symlink a un archivo se sigue. Un symlink roto con la extensión
//! correcta queda en la lista, con error de I/O, y la carpeta sigue.
//!
//! Los `*.tmp-*` de más de 30 minutos no se borran en este crate. Borrarlos
//! es escritura y queda para el PR de guardado.
//!
//! # Ids y nombres
//!
//! `open_root` no arma el árbol. De cada show recorre las claves del objeto
//! de arriba y se queda con el último `name` string, como `JSON.parse`
//! (`files.ts:1377`, `parseJSON` en `files.ts:1373-1390`). Un `name` adentro
//! de `slides` o de `books` no cuenta. La lectura es de a 8 KiB y suelta lo ya
//! consumido. Si el archivo se corta después de un valor de la raíz, el
//! registro igual entra (M28). El parseo completo, en `load_show` /
//! `load_bible`, también es last-wins.
//!
//! Un `name` `""` que es el último gana, como `JSON.parse`. El índice no
//! lo muestra: usa el tallo. FreeShow, al abrir (`loadShow`,
//! `responsesMain.ts:348-353` → `parseJSON`), se queda con el vacío. Es
//! divergencia de presentación.
//!
//! Decisión aprobada para un `.fsb`: el listado usa el último `name` de la
//! raíz que aparece antes de `books` y no lee ese valor. `readBiblesFolder`
//! (`responsesMain.ts:338-345`) lista por el archivo y no parsea. Un `name`
//! posterior a `books` lo ve `load_bible`, que es `loadScripture`
//! (`responsesMain.ts:311-319`) → `loadFile` → `parseJSON`
//! (`files.ts:1373-1390`) y se queda con el último.
//! Un par `\uD83D\uDE4C` se lee igual que el parser completo. Un surrogate
//! suelto en el `name` no tira el id: el nombre del registro es el tallo y
//! queda un [`ih_model::DiagnosticKind::NameFallback`].
//! El costo es lineal en el objeto de arriba: los valores se saltean sin
//! construir el modelo, y la memoria extra del índice es el id y el nombre.
//! [`DataRoot::load_show`] y [`DataRoot::load_bible`] parsean el archivo
//! completo cuando se piden.
//!
//! `read_show` busca por el id de la tupla, no por el nombre del archivo.
//! Un id vacío no entra al índice (FreeShow lo reescribiría; acá no).
//! Dos archivos con el mismo id se listan los dos y `read_show` /
//! `load_show` devuelven [`StoreError::DuplicateShowId`]. El disco no se toca.
//!
//! La colisión de *nombres de archivo* no corta `open_root` y no es una regla
//! de FreeShow. `normalizeFileNameForMatch` (`files.ts:822`) solo se usa en
//! `fileNamesMatch` (`files.ts:819`), y eso solo al buscar un medio perdido
//! (`files.ts:923`). Al cargar, `A.show` y `a.show` en Linux son dos shows
//! válidos. Acá los dos se listan, [`DataRoot::read_show`] los encuentra por
//! id y [`DataRoot::load_show`] parsea cada uno. El
//! [`ih_model::DiagnosticKind::NameCollision`] es
//! solo un aviso nuestro: la UI usa el id, nunca el nombre, así que ninguno
//! queda inaccesible. [`DataRoot::shows_named`] y [`DataRoot::bibles_named`]
//! devuelven [`StoreError::AmbiguousName`] cuando la búsqueda es por ese
//! nombre. La clave (NFC y después `to_lowercase`; `ß` no pasa a `ss`) no se
//! escribe. Dos archivos con tallos distintos y el mismo `name` de JSON no
//! son esta colisión: la búsqueda los devuelve a los dos.
//!
//! Un `.show` que FreeShow rescataría (`parseJSON`: clave repetida o el
//! corte en el primer `}}]`) se carga en [`DataRoot::load_show`] con
//! [`ih_model::parse_show_compat`]. El aviso queda en [`crate::LoadedShow`].
//! El índice no rescata: si el `id` y el `name` están antes del corte, el
//! registro igual los tiene. El archivo original sigue igual.
//!
//! # Tope de tamaño
//!
//! [`MAX_DOCUMENT_BYTES`] es 256 MiB, el mismo para `.show`, `.fsb` y los
//! JSON de Config. FreeShow no tiene tope: es una divergencia deliberada.
//! Antes de leer se mira `metadata().len()`. Si pasa el tope, el registro
//! queda con [`FileFailure::TooLarge`] y `open_root` sigue. La lectura usa
//! `take(tope + 1)` por si el archivo crece entre el stat y el `read`.
//!
//! Un archivo que no se puede indexar (show, biblia o JSON de Config) deja
//! su [`FileFailure`] en ese registro. El resto de la carpeta carga.
//!
//! `Shows/`, `Bibles/` o `Config/` pueden faltar, ser un archivo o no
//! poder leerse. `readFolder` (`files.ts:60-68`) y `readFolderAsync`
//! (`files.ts:133-139`) devuelven `[]`. Esa sección queda vacía,
//! [`DataRoot::diagnostics`] trae el path y el error, y el resto carga.
//! `Bibles` es el valor de `dataFolderNames.scriptures` (`files.ts:359`):
//! no se busca una carpeta llamada `scriptures`. Si la raíz misma no se
//! puede listar (`chmod 000`), `open_root` igual es `Ok` y el diagnóstico
//! trae ese path. `Err` es que no exista, que no sea una carpeta, que
//! `metadata` falle, o que el path no se pueda resolver.

#![forbid(unsafe_code)]

mod bible_sqlite;
mod document;
mod error;
mod header;
mod paths;
mod root;
mod save;
mod scan;
mod search_index;

#[cfg(test)]
mod qa_fuzz;

pub use bible_sqlite::{MyBibleError, read_mybible};
pub use document::{
    BIBLES_FOLDER, BibleRecord, CONFIG_FOLDER, ConfigFiles, Document, LoadedBible, LoadedShow,
    ProjectRef, SHOWS_FOLDER, ShowRecord, StartupConfig,
};
pub use error::{DocumentKind, EntryKind, FileFailure, IoFailure, ShowId, StoreError};
pub use paths::MAX_DOCUMENT_BYTES;
pub use root::{DataRoot, FolderDiagnostic, open_root, read_local_bible};
pub use search_index::{SearchHit, SearchIndex, SearchIndexError};

pub use save::{SaveError, ShowDocument};
