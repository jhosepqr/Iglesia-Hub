//! Abre la carpeta y arma el índice. Toda la lectura pasa por `read_shared`.

use crate::document::{
    BIBLES_FOLDER, BibleRecord, CONFIG_FOLDER, ConfigFiles, Document, LoadedBible, LoadedShow,
    ProjectRef, SHOWS_FOLDER, ShowRecord, StartupConfig,
};
use crate::error::{DocumentKind, EntryKind, FileFailure, IoFailure, ShowId, StoreError};
use crate::header::{self, DocKind};
use crate::paths::{self, read_shared};
use crate::scan::{self, Candidate};
use camino::{Utf8Path, Utf8PathBuf};
use ih_model::{
    CompatShow, Diagnostic, DiagnosticKind, Lenient, ParseError, Parsed, Project, ProjectFile,
    Settings, parse_bible, parse_events, parse_overlays, parse_projects, parse_settings,
    parse_show_compat, parse_stage, parse_synced_settings, parse_templates, parse_themes,
};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;

/// Carpeta de datos ya indexada. No tiene métodos de escritura.
#[derive(Debug)]
pub struct DataRoot {
    path: Utf8PathBuf,
    shows: Vec<ShowRecord>,
    shows_by_id: HashMap<String, Vec<usize>>,
    bibles: Vec<BibleRecord>,
    bibles_by_id: HashMap<String, Vec<usize>>,
    config: ConfigFiles,
    settings: Document<Settings>,
    startup: Document<StartupConfig>,
    non_utf8: Vec<PathBuf>,
    folders: Vec<FolderDiagnostic>,
}

/// `Shows/`, `Bibles/` o `Config/` no se pudo listar. `readFolder`
/// (`src/electron/utils/files.ts:60-68`, `main`) y `readFolderAsync`
/// (`files.ts:133-139`) devuelven `[]` ante cualquier error. La sección
/// queda vacía y el resto de la raíz carga.
///
/// `failure.kind` distingue el caso. [`std::io::ErrorKind::NotFound`] es
/// que la carpeta no está: en una raíz nueva es lo normal. Otro kind
/// ([`std::io::ErrorKind::NotADirectory`],
/// [`std::io::ErrorKind::PermissionDenied`], …) es que no se pudo leer.
///
/// `Bibles` es `dataFolderNames.scriptures` (`files.ts:359`). No hay una
/// carpeta llamada `scriptures`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderDiagnostic {
    pub path: Utf8PathBuf,
    pub failure: IoFailure,
}

impl DataRoot {
    /// Raíz que se abrió, absoluta y sin prefijo `\\?\`.
    #[must_use]
    pub fn path(&self) -> &Utf8Path {
        &self.path
    }

    /// Shows, incluidos los que no se pudieron indexar. Ordenados por path.
    ///
    /// Estar en esta lista no quiere decir que [`Self::load_show`] cierre.
    /// El índice recorre las claves de la raíz y se queda con el último
    /// `name` (`JSON.parse`, `files.ts:1377`). Un archivo truncado después
    /// de un valor, o con un JSON que el parser completo rechaza, igual
    /// aparece acá y falla recién al cargarlo (M28).
    #[must_use]
    pub fn list_shows(&self) -> &[ShowRecord] {
        &self.shows
    }

    /// Por id de la tupla. No parsea el árbol: es el registro del índice.
    /// Un id repetido es [`StoreError::DuplicateShowId`].
    pub fn read_show(&self, id: &ShowId) -> Result<&ShowRecord, StoreError> {
        let Some(indexes) = self.shows_by_id.get(id.as_str()) else {
            return Err(StoreError::ShowNotFound { id: id.clone() });
        };
        self.one_show(id, indexes)
    }

    /// Por `name` del JSON o por el tallo del archivo. La comparación es NFC y
    /// después `to_lowercase`.
    ///
    /// Si ese nombre es la clave de más de un archivo, [`StoreError::AmbiguousName`].
    /// Dos archivos con tallos distintos y el mismo `name` de JSON se devuelven
    /// los dos: no es una colisión de archivo.
    pub fn shows_named(&self, name: &str) -> Result<Vec<&ShowRecord>, StoreError> {
        named(
            &self.shows,
            name,
            EntryKind::Show,
            |record| record.file_name.as_str(),
            |record| record.name.as_deref(),
            |record| record.path.clone(),
        )
    }

    /// Parsea el `.show` completo. Respeta [`crate::MAX_DOCUMENT_BYTES`].
    /// Un id repetido es [`StoreError::DuplicateShowId`], sin leer el archivo.
    ///
    /// Si el archivo cambió y el id de la tupla ya no es `id`,
    /// [`StoreError::Stale`]. Un BOM UTF-8 es [`StoreError::ShowLoad`]:
    /// `parseJSON` (`files.ts:1377`) lo rechaza y no se llama al parser
    /// que lo quita. Un show de [`Self::list_shows`] puede fallar
    /// acá: el índice no valida el resto del JSON (M28).
    pub fn load_show(&self, id: &ShowId) -> Result<LoadedShow, StoreError> {
        let record = self.read_show(id)?;
        match read_shared(&record.path) {
            Ok(bytes) if starts_with_utf8_bom(&bytes) => Err(bom_load(id.clone(), &record.path)),
            Ok(bytes) => match parse_show_compat(&bytes) {
                Ok(parsed) => {
                    let (file, compat) = match parsed {
                        CompatShow::Exact(file) => (file, None),
                        CompatShow::Recovered { file, warning } => (file, Some(warning)),
                    };
                    if file.id != id.as_str() {
                        return Err(StoreError::Stale {
                            expected: id.as_str().to_owned(),
                            found: file.id,
                            path: record.path.clone(),
                        });
                    }
                    Ok(LoadedShow { file, compat })
                }
                Err(error) => Err(StoreError::ShowLoad {
                    id: id.clone(),
                    failure: FileFailure::Parse(error),
                }),
            },
            Err(failure) => Err(StoreError::ShowLoad {
                id: id.clone(),
                failure,
            }),
        }
    }

    /// Biblias, incluidas las que no se pudieron indexar. Ordenadas por path.
    ///
    /// Decisión aprobada. El listado usa el último `name` string de la raíz
    /// que aparece antes de `books`, y no lee el valor de `books`. FreeShow
    /// tampoco parsea la biblia para listarla: `readBiblesFolder`
    /// (`src/electron/IPC/responsesMain.ts:338-345`, `main`) devuelve
    /// `{ path, name }` y el nombre es `name.replace(/\.fsb$/i, "")` en la
    /// línea 343. Si no hay un `name` antes de `books`, este registro usa
    /// el tallo del archivo. Un `name` que venga después de `books` no
    /// entra acá.
    ///
    /// [`Self::load_bible`] parsea el archivo entero y se queda con el
    /// último `name`, como `JSON.parse`. Es `loadScripture`
    /// (`responsesMain.ts:311-319`) → `loadFile` (`files.ts:447-459`) →
    /// `parseJSON` (`files.ts:1373-1390`, `JSON.parse` en `files.ts:1377`).
    #[must_use]
    pub fn list_bibles(&self) -> &[BibleRecord] {
        &self.bibles
    }

    /// Por id de la tupla. No parsea el árbol. Un objeto suelto no tiene ese id.
    ///
    /// Una entrada `*.FSB` que en este sistema de archivos no es `<tallo>.fsb`
    /// no tiene id: `loadScripture` abre la extensión en minúsculas.
    pub fn read_bible(&self, id: &str) -> Result<&BibleRecord, StoreError> {
        let Some(indexes) = self.bibles_by_id.get(id) else {
            return Err(StoreError::BibleNotFound { id: id.to_owned() });
        };
        if indexes.len() > 1 {
            return Err(StoreError::DuplicateBibleId {
                id: id.to_owned(),
                paths: paths_of_bibles(&self.bibles, indexes),
            });
        }
        Ok(&self.bibles[indexes[0]])
    }

    /// Parsea el `.fsb` completo. Respeta [`crate::MAX_DOCUMENT_BYTES`] y
    /// [`StoreError::DuplicateBibleId`]. El path es el del registro, que ya
    /// pasó el criterio de `<tallo>.fsb`.
    ///
    /// Si el archivo cambió y el id de la tupla ya no es `id`,
    /// [`StoreError::Stale`]. Un BOM UTF-8 es [`StoreError::BibleLoad`]:
    /// `loadScripture` usa `loadFile`, que llama a `parseJSON`
    /// (`files.ts:1377`). Un objeto suelto no tiene ese id.
    pub fn load_bible(&self, id: &str) -> Result<LoadedBible, StoreError> {
        let record = self.read_bible(id)?;
        match read_shared(&record.path) {
            Ok(bytes) if starts_with_utf8_bom(&bytes) => Err(bom_bible_load(id, &record.path)),
            Ok(bytes) => match parse_bible(&bytes) {
                Ok(parsed) => {
                    let found = parsed
                        .value
                        .id()
                        .and_then(Lenient::as_str)
                        .unwrap_or("")
                        .to_owned();
                    if found != id {
                        return Err(StoreError::Stale {
                            expected: id.to_owned(),
                            found,
                            path: record.path.clone(),
                        });
                    }
                    Ok(LoadedBible {
                        file: parsed.value,
                        diagnostics: parsed.diagnostics,
                    })
                }
                Err(error) => Err(StoreError::BibleLoad {
                    id: id.to_owned(),
                    failure: FileFailure::Parse(error),
                }),
            },
            Err(failure) => Err(StoreError::BibleLoad {
                id: id.to_owned(),
                failure,
            }),
        }
    }

    /// Por `name` del JSON o por el tallo del archivo. Misma regla que
    /// [`Self::shows_named`].
    pub fn bibles_named(&self, name: &str) -> Result<Vec<&BibleRecord>, StoreError> {
        named(
            &self.bibles,
            name,
            EntryKind::Bible,
            |record| record.file_name.as_str(),
            |record| record.name.as_deref(),
            |record| record.path.clone(),
        )
    }

    #[must_use]
    pub fn config(&self) -> &ConfigFiles {
        &self.config
    }

    #[must_use]
    pub fn projects(&self) -> &Document<ProjectFile> {
        &self.config.projects
    }

    /// Proyectos cuya clave del mapa cierra con un [`Project`].
    ///
    /// Si el archivo falta o no parsea, el vec va vacío. El estado está en
    /// [`Self::projects`].
    #[must_use]
    pub fn list_projects(&self) -> Vec<ProjectRef<'_>> {
        let Some(file) = self.config.projects.value() else {
            return Vec::new();
        };
        let Some(map) = file.projects.as_ref().and_then(ih_model::Lenient::as_valid) else {
            return Vec::new();
        };
        map.iter()
            .filter_map(|(id, item)| item.as_valid().map(|project| project_ref(id, project)))
            .collect()
    }

    /// Por la clave de `projects`, que es el id en FreeShow.
    pub fn read_project(&self, id: &str) -> Result<ProjectRef<'_>, StoreError> {
        match &self.config.projects {
            Document::Missing => Err(StoreError::ProjectNotFound { id: id.to_owned() }),
            Document::Failed { path, failure } => Err(StoreError::Unreadable {
                kind: DocumentKind::Projects,
                path: path.clone(),
                failure: failure.clone(),
            }),
            Document::Loaded { value, path, .. } => {
                let Some(map) = value
                    .projects
                    .as_ref()
                    .and_then(ih_model::Lenient::as_valid)
                else {
                    return Err(StoreError::ProjectShape {
                        id: id.to_owned(),
                        path: path.clone(),
                    });
                };
                let Some((key, item)) = map.iter().find(|(key, _)| *key == id) else {
                    return Err(StoreError::ProjectNotFound { id: id.to_owned() });
                };
                let Some(project) = item.as_valid() else {
                    return Err(StoreError::ProjectShape {
                        id: id.to_owned(),
                        path: path.clone(),
                    });
                };
                Ok(project_ref(key, project))
            }
        }
    }

    /// Por el `name` del proyecto. Puede haber más de uno.
    #[must_use]
    pub fn projects_named(&self, name: &str) -> Vec<ProjectRef<'_>> {
        self.list_projects()
            .into_iter()
            .filter(|entry| entry.name == Some(name))
            .collect()
    }

    /// `settings.json` en la raíz, si esta carpeta es también userData.
    #[must_use]
    pub fn settings(&self) -> &Document<Settings> {
        &self.settings
    }

    /// `config.json` en la raíz. Sin secretos de providers.
    #[must_use]
    pub fn startup_config(&self) -> &Document<StartupConfig> {
        &self.startup
    }

    /// Nombres que Win32 devolvió y no son UTF-8. No se reescribieron.
    #[must_use]
    pub fn non_utf8_paths(&self) -> &[PathBuf] {
        &self.non_utf8
    }

    /// Carpetas que no se pudieron listar. El resto de la raíz igual cargó.
    ///
    /// Incluye la raíz misma cuando esa carpeta no se puede listar
    /// (`chmod 000`). `open_root` igual devuelve `Ok`: `readFolder`
    /// (`files.ts:60-68`) devuelve `[]`. Ese diagnóstico es este slice,
    /// con el path de la raíz.
    ///
    /// `failure.kind` distingue «no está» de «no se pudo leer».
    /// [`std::io::ErrorKind::NotFound`] es que `Shows/`, `Bibles/` o
    /// `Config/` no existe: en una carpeta nueva es lo esperable y la
    /// sección queda vacía. Otro kind es un error de lectura. La UI los
    /// distingue por `failure.kind`.
    ///
    /// `open_root` devuelve `Err` solo si la raíz no existe
    /// ([`StoreError::NotFound`]), no es una carpeta
    /// ([`StoreError::NotADirectory`]), `metadata` falla por otro motivo
    /// o no se puede resolver el path ([`StoreError::Io`]), o el path
    /// absoluto no es UTF-8 ([`StoreError::PathNotUtf8`]). No poder
    /// listarla no es `Err`.
    #[must_use]
    pub fn diagnostics(&self) -> &[FolderDiagnostic] {
        &self.folders
    }

    fn one_show(&self, id: &ShowId, indexes: &[usize]) -> Result<&ShowRecord, StoreError> {
        if indexes.len() > 1 {
            return Err(StoreError::DuplicateShowId {
                id: id.clone(),
                paths: paths_of_shows(&self.shows, indexes),
            });
        }
        Ok(&self.shows[indexes[0]])
    }
}

/// Read an independent FSB selected by the operator, including a bare Bible object.
pub fn read_local_bible(path: &Utf8Path) -> Result<LoadedBible, FileFailure> {
    let bytes = read_shared(path)?;
    let parsed = parse_bible(&bytes).map_err(FileFailure::Parse)?;
    Ok(LoadedBible {
        file: parsed.value,
        diagnostics: parsed.diagnostics,
    })
}

fn project_ref<'a>(id: &'a str, project: &'a Project) -> ProjectRef<'a> {
    ProjectRef {
        id,
        name: project.name.typed().map(String::as_str),
        project,
    }
}

fn named<'a, T>(
    records: &'a [T],
    name: &str,
    kind: EntryKind,
    file_name: impl Fn(&T) -> &str,
    json_name: impl Fn(&T) -> Option<&str>,
    path: impl Fn(&T) -> Utf8PathBuf,
) -> Result<Vec<&'a T>, StoreError> {
    let key = scan::collision_key(name);
    let ambiguous = ambiguous_paths(records, &key, &file_name, &path);
    if !ambiguous.is_empty() {
        return Err(StoreError::AmbiguousName {
            kind,
            name: name.to_owned(),
            paths: ambiguous,
        });
    }
    Ok(records
        .iter()
        .filter(|record| {
            let file = file_name(record);
            query_hits_file(file, &key)
                || json_name(record).is_some_and(|json| scan::collision_key(json) == key)
        })
        .collect())
}

fn query_hits_file(file_name: &str, key: &str) -> bool {
    scan::collision_key(file_name) == key
        || scan::stem_of(file_name).is_some_and(|stem| scan::collision_key(&stem) == key)
}

fn ambiguous_paths<T>(
    records: &[T],
    query_key: &str,
    file_name: impl Fn(&T) -> &str,
    path: impl Fn(&T) -> Utf8PathBuf,
) -> Vec<Utf8PathBuf> {
    let groups = scan::colliding_paths(
        records
            .iter()
            .map(|record| (file_name(record), path(record))),
    );
    let mut out = Vec::new();
    for (group_key, paths) in groups {
        let stem_key = group_key
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .unwrap_or(group_key.as_str());
        if query_key == group_key || query_key == stem_key {
            out.extend(paths);
        }
    }
    out.sort();
    out.dedup();
    out
}

fn paths_of_shows(records: &[ShowRecord], indexes: &[usize]) -> Vec<Utf8PathBuf> {
    indexes
        .iter()
        .map(|index| records[*index].path.clone())
        .collect()
}

fn paths_of_bibles(records: &[BibleRecord], indexes: &[usize]) -> Vec<Utf8PathBuf> {
    indexes
        .iter()
        .map(|index| records[*index].path.clone())
        .collect()
}

/// Lee la carpeta y arma el índice. No crea directorios y no escribe archivos.
///
/// Un archivo ilegible no corta: queda en la lista con su error. Una colisión
/// de nombres tampoco: los archivos quedan listados, con
/// [`DiagnosticKind::NameCollision`], y [`DataRoot::shows_named`] devuelve
/// [`StoreError::AmbiguousName`]. Un show de la lista puede igual fallar en
/// [`DataRoot::load_show`]: el índice no arma el árbol (M28).
///
/// `Shows/`, `Bibles/` (`dataFolderNames.scriptures`, la carpeta se llama
/// `Bibles`) o `Config/` pueden no existir, no ser carpetas o no poder
/// leerse. `readFolder` (`files.ts:60-68`) y `readFolderAsync`
/// (`files.ts:133-139`) devuelven `[]` en esos casos. Acá la sección queda
/// vacía, [`DataRoot::diagnostics`] trae el path y el error, y el resto
/// carga.
///
/// `Ok` también si la raíz existe, es una carpeta y `metadata` cierra, pero
/// no se puede listar. `readFolder` devuelve `[]` ante ese error. El fallo
/// queda en [`DataRoot::diagnostics`] con el path de la raíz. `chmod 000`
/// es ese caso: `stat` cierra y `read_dir` no.
///
/// `Err` es exactamente:
/// - el path no existe: [`StoreError::NotFound`];
/// - el path existe y no es una carpeta: [`StoreError::NotADirectory`];
/// - no se puede resolver el path, o `metadata` de la raíz falla por otro
///   motivo: [`StoreError::Io`];
/// - el path absoluto no es UTF-8: [`StoreError::PathNotUtf8`].
pub fn open_root(path: &Utf8Path) -> Result<DataRoot, StoreError> {
    let path = paths::absolute_utf8(path)?;
    match paths::metadata(&path) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(StoreError::NotADirectory { path }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(StoreError::NotFound { path });
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotADirectory => {
            return Err(StoreError::NotADirectory { path });
        }
        Err(source) => return Err(StoreError::Io { path, source }),
    }

    let mut non_utf8 = Vec::new();
    let mut folders = Vec::new();
    if let Err(error) = paths::read_dir(&path) {
        note_folder(&mut folders, path.clone(), IoFailure::new(&error));
    }
    let shows = load_shows(&path, &mut non_utf8, &mut folders);
    let bibles = load_bibles(&path, &mut non_utf8, &mut folders);
    let config = load_config(&path.join(CONFIG_FOLDER), &mut non_utf8, &mut folders);
    non_utf8.sort();
    non_utf8.dedup();

    let shows = index_shows(shows);
    let bibles = index_bibles(bibles);
    let settings = load_model(&path.join("settings.json"), parse_settings);
    let startup = load_startup(&path.join("config.json"));

    Ok(DataRoot {
        path,
        shows: shows.records,
        shows_by_id: shows.by_id,
        bibles: bibles.records,
        bibles_by_id: bibles.by_id,
        config,
        settings,
        startup,
        non_utf8,
        folders,
    })
}

fn load_shows(
    root: &Utf8Path,
    non_utf8: &mut Vec<PathBuf>,
    folders: &mut Vec<FolderDiagnostic>,
) -> Vec<ShowRecord> {
    let dir = root.join(SHOWS_FOLDER);
    match scan::list_extension(&dir, "show", non_utf8) {
        Ok(candidates) => candidates.into_iter().map(read_show_file).collect(),
        Err(failure) => {
            note_folder(folders, dir, failure);
            Vec::new()
        }
    }
}

fn load_bibles(
    root: &Utf8Path,
    non_utf8: &mut Vec<PathBuf>,
    folders: &mut Vec<FolderDiagnostic>,
) -> Vec<BibleRecord> {
    let dir = root.join(BIBLES_FOLDER);
    match scan::list_extension(&dir, "fsb", non_utf8) {
        Ok(candidates) => candidates.into_iter().map(read_bible_file).collect(),
        Err(failure) => {
            note_folder(folders, dir, failure);
            Vec::new()
        }
    }
}

fn note_folder(folders: &mut Vec<FolderDiagnostic>, path: Utf8PathBuf, failure: IoFailure) {
    folders.push(FolderDiagnostic { path, failure });
}

fn read_show_file(candidate: Candidate) -> ShowRecord {
    let stem = scan::stem_of(&candidate.file_name);
    if !scan::is_show_load_target(&candidate) {
        let file_name = candidate.file_name;
        return ShowRecord {
            id: None,
            name: stem,
            path: candidate.path,
            diagnostics: vec![show_case(&file_name)],
            error: None,
            same_id: Vec::new(),
            file_name,
        };
    }
    let read = match header::read_header(&candidate.path, DocKind::Show) {
        Ok(header::HeaderRead::LeadingBom) => return stopped_show(candidate, stem),
        Ok(header::HeaderRead::Parsed(header)) => Ok(header),
        Err(failure) => Err(failure),
    };
    let mut record = ShowRecord {
        id: None,
        name: stem.clone(),
        file_name: candidate.file_name,
        path: candidate.path,
        diagnostics: Vec::new(),
        error: None,
        same_id: Vec::new(),
    };
    match read {
        Ok(header) => {
            record.id = header.id.as_deref().and_then(ShowId::new);
            apply_name(
                &mut record.name,
                &mut record.diagnostics,
                header,
                stem,
                &record.file_name,
            );
        }
        Err(failure) => {
            record.error = Some(failure);
        }
    }
    record
}

fn read_bible_file(candidate: Candidate) -> BibleRecord {
    let stem = scan::stem_of(&candidate.file_name);
    if !scan::is_scripture_load_target(&candidate) {
        let file_name = candidate.file_name;
        return BibleRecord {
            id: None,
            name: stem,
            path: candidate.path,
            diagnostics: vec![scripture_case(&file_name)],
            error: None,
            same_id: Vec::new(),
            file_name,
        };
    }
    let read = match header::read_header(&candidate.path, DocKind::Bible) {
        Ok(header::HeaderRead::LeadingBom) => return stopped_bible(candidate, stem),
        Ok(header::HeaderRead::Parsed(header)) => Ok(header),
        Err(failure) => Err(failure),
    };
    let mut record = BibleRecord {
        id: None,
        name: stem.clone(),
        file_name: candidate.file_name,
        path: candidate.path,
        diagnostics: Vec::new(),
        error: None,
        same_id: Vec::new(),
    };
    match read {
        Ok(header) => {
            record.id = header.id.clone().filter(|id| !id.is_empty());
            apply_name(
                &mut record.name,
                &mut record.diagnostics,
                header,
                stem,
                &record.file_name,
            );
        }
        Err(failure) => {
            record.error = Some(failure);
        }
    }
    record
}

fn apply_name(
    name: &mut Option<String>,
    diagnostics: &mut Vec<Diagnostic>,
    header: header::Header,
    stem: Option<String>,
    file_name: &str,
) {
    if header.name_rejected {
        *name = stem;
        diagnostics.push(name_fallback(file_name));
        return;
    }
    *name = header.name.or(stem);
}

fn show_case(file_name: &str) -> Diagnostic {
    let exact = scan::show_load_name(file_name).unwrap_or_else(|| file_name.to_owned());
    Diagnostic {
        path: file_name.to_owned(),
        kind: DiagnosticKind::ShowCase,
        message: format!(
            "loadShowsCache (files.ts:1229) y loadShowsAsync (files.ts:1311) reabren `{exact}`; este archivo es `{file_name}` y en este sistema de archivos no es el mismo. loadShows (files.ts:1078-1087) sí leería el nombre original: es la excepción, y no es el camino de carga normal"
        ),
    }
}

fn name_fallback(file_name: &str) -> Diagnostic {
    Diagnostic {
        path: file_name.to_owned(),
        kind: DiagnosticKind::NameFallback,
        message: format!(
            "el name de `{file_name}` no se pudo leer (surrogate suelto u otro escape); el índice usa el tallo. El parser completo rechaza el archivo"
        ),
    }
}

const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

fn starts_with_utf8_bom(bytes: &[u8]) -> bool {
    bytes.starts_with(&UTF8_BOM)
}

fn stopped_show(candidate: Candidate, stem: Option<String>) -> ShowRecord {
    ShowRecord {
        id: None,
        name: stem,
        path: candidate.path,
        diagnostics: vec![leading_bom(&candidate.file_name)],
        error: None,
        same_id: Vec::new(),
        file_name: candidate.file_name,
    }
}

fn stopped_bible(candidate: Candidate, stem: Option<String>) -> BibleRecord {
    BibleRecord {
        id: None,
        name: stem,
        path: candidate.path,
        diagnostics: vec![leading_bom(&candidate.file_name)],
        error: None,
        same_id: Vec::new(),
        file_name: candidate.file_name,
    }
}

fn leading_bom(file_name: &str) -> Diagnostic {
    let rescue = "slice(0, indexOf(\"}}]\")+3)";
    Diagnostic {
        path: file_name.to_owned(),
        kind: DiagnosticKind::LeadingBom,
        message: format!(
            "parseJSON (files.ts:1377) hace JSON.parse y rechaza el BOM UTF-8 que readFile (files.ts:49-58) deja adelante. El rescate {rescue} no lo saca. FreeShow no abre `{file_name}`. loadFile (files.ts:447-459) usa el mismo parseJSON, y loadScripture abre el .fsb por ahí"
        ),
    }
}

fn bom_failure(path: &Utf8Path) -> FileFailure {
    FileFailure::Parse(ParseError::Encoding {
        message: leading_bom(path.file_name().unwrap_or(path.as_str())).message,
        path: Some(path.to_string()),
    })
}

fn bom_load(id: ShowId, path: &Utf8Path) -> StoreError {
    StoreError::ShowLoad {
        id,
        failure: bom_failure(path),
    }
}

fn bom_bible_load(id: &str, path: &Utf8Path) -> StoreError {
    StoreError::BibleLoad {
        id: id.to_owned(),
        failure: bom_failure(path),
    }
}

fn scripture_case(file_name: &str) -> Diagnostic {
    let exact = scan::scripture_load_name(file_name).unwrap_or_else(|| file_name.to_owned());
    Diagnostic {
        path: file_name.to_owned(),
        kind: DiagnosticKind::ScriptureCase,
        message: format!(
            "loadScripture abre `{exact}` con la extensión en minúsculas; este archivo es `{file_name}` y en este sistema de archivos no es el mismo"
        ),
    }
}

fn load_config(
    dir: &Utf8Path,
    non_utf8: &mut Vec<PathBuf>,
    folders: &mut Vec<FolderDiagnostic>,
) -> ConfigFiles {
    if let Err(failure) = scan::note_non_utf8(dir, non_utf8) {
        note_folder(folders, dir.to_path_buf(), failure);
        return ConfigFiles::all_missing();
    }
    ConfigFiles {
        projects: load_model(&dir.join("projects.json"), parse_projects),
        synced_settings: load_model(&dir.join("settings_synced.json"), parse_synced_settings),
        themes: load_model(&dir.join("themes.json"), parse_themes),
        stage: load_model(&dir.join("stage.json"), parse_stage),
        overlays: load_model(&dir.join("overlays.json"), parse_overlays),
        templates: load_model(&dir.join("templates.json"), parse_templates),
        events: load_model(&dir.join("events.json"), parse_events),
    }
}

fn load_model<T>(
    path: &Utf8Path,
    parse: fn(&[u8]) -> Result<Parsed<T>, ParseError>,
) -> Document<T> {
    match classify_file(path) {
        Ok(FileState::Missing) => Document::Missing,
        Ok(FileState::File) => match read_shared(path) {
            Ok(bytes) => match parse(&bytes) {
                Ok(parsed) => Document::Loaded {
                    path: path.to_path_buf(),
                    value: parsed.value,
                    diagnostics: parsed.diagnostics,
                },
                Err(error) => Document::Failed {
                    path: path.to_path_buf(),
                    failure: FileFailure::Parse(error),
                },
            },
            Err(failure) => Document::Failed {
                path: path.to_path_buf(),
                failure,
            },
        },
        Err(failure) => Document::Failed {
            path: path.to_path_buf(),
            failure: FileFailure::Io(failure),
        },
    }
}

enum FileState {
    Missing,
    File,
}

fn classify_file(path: &Utf8Path) -> Result<FileState, crate::IoFailure> {
    match paths::metadata(path) {
        Ok(meta) if meta.is_file() => Ok(FileState::File),
        Ok(_) => Err(crate::IoFailure::message(
            std::io::ErrorKind::Other,
            "no es un archivo",
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(FileState::Missing),
        Err(error) => Err(crate::IoFailure::new(&error)),
    }
}

fn load_startup(path: &Utf8Path) -> Document<StartupConfig> {
    match classify_file(path) {
        Ok(FileState::Missing) => Document::Missing,
        Err(failure) => Document::Failed {
            path: path.to_path_buf(),
            failure: FileFailure::Io(failure),
        },
        Ok(FileState::File) => match read_shared(path) {
            Err(failure) => Document::Failed {
                path: path.to_path_buf(),
                failure,
            },
            Ok(bytes) => parse_startup(path, &bytes),
        },
    }
}

fn parse_startup(path: &Utf8Path, bytes: &[u8]) -> Document<StartupConfig> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let Ok(text) = std::str::from_utf8(bytes) else {
        return failed_startup(
            path,
            ParseError::Encoding {
                message: "config.json no es UTF-8".to_owned(),
                path: Some(path.to_string()),
            },
        );
    };
    if text.trim().is_empty() {
        return failed_startup(
            path,
            ParseError::Empty {
                path: Some(path.to_string()),
            },
        );
    }
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(error) => {
            return failed_startup(
                path,
                ParseError::Syntax {
                    message: error.to_string(),
                    line: Some(error.line()),
                    column: Some(error.column()),
                    path: Some(path.to_string()),
                },
            );
        }
    };
    let Some(object) = value.as_object() else {
        return failed_startup(
            path,
            ParseError::Shape {
                message: "config.json tiene que ser un objeto".to_owned(),
                line: None,
                column: None,
                path: Some(path.to_string()),
            },
        );
    };
    let mut diagnostics = Vec::new();
    let config = StartupConfig {
        loaded: take_bool(object, "loaded", &mut diagnostics),
        maximized: take_bool(object, "maximized", &mut diagnostics),
        data_path: take_string(object, "dataPath", &mut diagnostics),
        disable_hardware_acceleration: take_bool(
            object,
            "disableHardwareAcceleration",
            &mut diagnostics,
        ),
        graphics_device: take_string(object, "graphicsDevice", &mut diagnostics),
    };
    Document::Loaded {
        path: path.to_path_buf(),
        value: config,
        diagnostics,
    }
}

fn failed_startup(path: &Utf8Path, error: ParseError) -> Document<StartupConfig> {
    Document::Failed {
        path: path.to_path_buf(),
        failure: FileFailure::Parse(error),
    }
}

fn take_bool(
    object: &serde_json::Map<String, Value>,
    key: &str,
    out: &mut Vec<Diagnostic>,
) -> Option<bool> {
    match object.get(key) {
        None | Some(Value::Null) => None,
        Some(Value::Bool(value)) => Some(*value),
        Some(_) => {
            out.push(type_mismatch(key, "bool o null"));
            None
        }
    }
}

fn take_string(
    object: &serde_json::Map<String, Value>,
    key: &str,
    out: &mut Vec<Diagnostic>,
) -> Option<String> {
    match object.get(key) {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => Some(value.clone()),
        Some(_) => {
            out.push(type_mismatch(key, "string o null"));
            None
        }
    }
}

fn type_mismatch(key: &str, expected: &str) -> Diagnostic {
    Diagnostic {
        path: key.to_owned(),
        kind: DiagnosticKind::TypeMismatch,
        message: format!("`{key}` se esperaba {expected}"),
    }
}

struct Indexed<T> {
    records: Vec<T>,
    by_id: HashMap<String, Vec<usize>>,
}

fn index_shows(records: Vec<ShowRecord>) -> Indexed<ShowRecord> {
    let mut records = records;
    records.sort_by(|left, right| left.path.cmp(&right.path));
    let mut by_id: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, record) in records.iter().enumerate() {
        if let Some(id) = &record.id {
            by_id.entry(id.as_str().to_owned()).or_default().push(index);
        }
    }
    for indexes in by_id.values() {
        if indexes.len() < 2 {
            continue;
        }
        let paths = paths_of_shows(&records, indexes);
        for index in indexes {
            records[*index].same_id.clone_from(&paths);
        }
    }
    note_name_collisions(
        &mut records,
        |record| record.file_name.as_str(),
        |record| &record.path,
        |record| &mut record.diagnostics,
    );
    Indexed { records, by_id }
}

fn index_bibles(records: Vec<BibleRecord>) -> Indexed<BibleRecord> {
    let mut records = records;
    records.sort_by(|left, right| left.path.cmp(&right.path));
    let mut by_id: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, record) in records.iter().enumerate() {
        if let Some(id) = &record.id {
            by_id.entry(id.clone()).or_default().push(index);
        }
    }
    for indexes in by_id.values() {
        if indexes.len() < 2 {
            continue;
        }
        let paths = paths_of_bibles(&records, indexes);
        for index in indexes {
            records[*index].same_id.clone_from(&paths);
        }
    }
    note_name_collisions(
        &mut records,
        |record| record.file_name.as_str(),
        |record| &record.path,
        |record| &mut record.diagnostics,
    );
    Indexed { records, by_id }
}

fn note_name_collisions<T>(
    records: &mut [T],
    file_name: impl Fn(&T) -> &str,
    path: impl Fn(&T) -> &Utf8Path,
    diagnostics: impl Fn(&mut T) -> &mut Vec<Diagnostic>,
) {
    let groups = scan::colliding_paths(
        records
            .iter()
            .map(|record| (file_name(record), path(record).to_path_buf())),
    );
    if groups.is_empty() {
        return;
    }
    let mut note_for: HashMap<Utf8PathBuf, Diagnostic> = HashMap::new();
    for paths in groups.values() {
        let listed = paths
            .iter()
            .map(|path| path.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let message = format!(
            "aviso de Iglesia Hub (FreeShow no lo marca al cargar): el nombre colisiona en NFC + minúsculas; los dos se leen por id: {listed}"
        );
        for path in paths {
            note_for.insert(
                path.clone(),
                Diagnostic {
                    path: path.file_name().unwrap_or("").to_owned(),
                    kind: DiagnosticKind::NameCollision,
                    message: message.clone(),
                },
            );
        }
    }
    for record in records {
        if let Some(note) = note_for.remove(path(record)) {
            diagnostics(record).push(note);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::open_root;
    use crate::error::{FileFailure, ShowId, StoreError};
    use crate::paths::{self, open_shared};
    use crate::{BIBLES_FOLDER, SHOWS_FOLDER};
    use camino::{Utf8Path, Utf8PathBuf};
    use ih_model::{DiagnosticKind, ParseError, parse_bible, parse_show_compat};
    use std::io::Write;

    // En macOS estos tests no se compilan: APFS no deja los dos nombres.
    #[cfg(not(target_os = "macos"))]
    use crate::error::EntryKind;
    #[cfg(all(unix, not(target_os = "macos")))]
    use std::ffi::OsString;
    #[cfg(all(unix, not(target_os = "macos")))]
    use std::os::unix::ffi::OsStringExt;
    #[cfg(not(target_os = "macos"))]
    use unicode_normalization::UnicodeNormalization;

    fn mkdir_all(path: &Utf8Path) {
        std::fs::create_dir_all(paths::path_for_os(path))
            .unwrap_or_else(|error| panic!("mkdir {path}: {error}"));
    }

    fn write_bytes(path: &Utf8Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            mkdir_all(parent);
        }
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(paths::path_for_os(path))
            .unwrap_or_else(|error| panic!("crear {path}: {error}"));
        file.write_all(bytes)
            .unwrap_or_else(|error| panic!("escribir {path}: {error}"));
    }

    fn temp_root(name: &str) -> (tempfile::TempDir, Utf8PathBuf) {
        let dir = tempfile::tempdir().expect("temp");
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf())
            .expect("temp utf-8")
            .join(name);
        mkdir_all(&root);
        (dir, root)
    }

    #[test]
    fn no_crea_carpetas_que_faltan() {
        let dir = tempfile::tempdir().expect("temp");
        let root = Utf8Path::from_path(dir.path()).expect("utf-8");
        let data = open_root(root).expect("carpeta vacía");
        assert!(data.list_shows().is_empty());
        assert!(data.list_bibles().is_empty());
        assert!(data.projects().is_missing());
        assert!(data.settings().is_missing());
        assert!(data.startup_config().is_missing());
        assert!(dir.path().read_dir().expect("leer").next().is_none());
    }

    #[test]
    fn carpeta_con_enie_y_nombre_unicode() {
        let (_dir, root) = temp_root("Iglesia ñ");
        write_bytes(
            &root.join(SHOWS_FOLDER).join("Canción.show"),
            r#"["c1",{"name":"Canción"}]"#.as_bytes(),
        );
        write_bytes(
            &root.join(BIBLES_FOLDER).join("Ñandú.fsb"),
            r#"["b1",{"name":"Ñandú","books":[]}]"#.as_bytes(),
        );
        let data = open_root(&root).expect("abrir");
        let show = data
            .read_show(&ShowId::new("c1").expect("id"))
            .expect("show");
        assert_eq!(show.name.as_deref(), Some("Canción"));
        assert!(show.path.as_str().contains("Iglesia ñ"));
        let bible = data.read_bible("b1").expect("biblia");
        assert_eq!(bible.name.as_deref(), Some("Ñandú"));
    }

    #[test]
    fn abre_un_path_de_mas_de_260() {
        let dir = tempfile::tempdir().expect("temp");
        let mut root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).expect("utf-8");
        let part = "a".repeat(50);
        while root.as_str().len() < 280 {
            root.push(&part);
        }
        let file = root.join(SHOWS_FOLDER).join("Canto.show");
        assert!(
            file.as_str().len() > 260,
            "el path de prueba tiene que pasar MAX_PATH, tiene {}",
            file.as_str().len()
        );
        write_bytes(&file, br#"["largo",{"name":"Largo"}]"#);
        let data = open_root(&root).expect("path largo");
        let show = data
            .read_show(&ShowId::new("largo").expect("id"))
            .expect("show");
        assert_eq!(show.name.as_deref(), Some("Largo"));
        assert!(show.error.is_none());
    }

    #[test]
    fn nombre_reservado_se_lee() {
        let (_dir, root) = temp_root("reservados");
        write_bytes(
            &root.join(SHOWS_FOLDER).join("CON.show"),
            br#"["con",{"name":"CON"}]"#,
        );
        let data = open_root(&root).expect("abrir");
        assert!(data.read_show(&ShowId::new("con").expect("id")).is_ok());
    }

    #[test]
    fn la_lectura_comparte_el_delete() {
        let dir = tempfile::tempdir().expect("temp");
        let path = Utf8Path::from_path(dir.path())
            .expect("utf-8")
            .join("Canto.show");
        std::fs::write(path.as_std_path(), b"[]").expect("escribir");
        let file = open_shared(&path).expect("abrir");
        std::fs::remove_file(paths::path_for_os(&path))
            .expect("FILE_SHARE_DELETE deja borrar con el lector abierto");
        drop(file);
    }

    /// APFS (el default de macOS) normaliza a NFD y no deja los dos
    /// archivos. En ext4 y en NTFS sí son dos: el índice avisa y no reescribe.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn nfc_y_nfd_en_disco_son_colision_y_no_se_reescriben() {
        let (_dir, root) = temp_root("colision");
        let shows = root.join(SHOWS_FOLDER);
        let nfc = "Canción.show";
        let nfd: String = "Canción".nfd().collect::<String>() + ".show";
        assert_ne!(nfc, nfd);
        let bytes_nfc = br#"["nfc",{"name":"NFC"}]"#;
        let bytes_nfd = br#"["nfd",{"name":"NFD"}]"#;
        write_bytes(&shows.join(nfc), bytes_nfc);
        write_bytes(&shows.join(&nfd), bytes_nfd);
        let data = open_root(&root).expect("la colisión no corta la carpeta");
        assert_eq!(data.list_shows().len(), 2);
        assert!(data.list_shows().iter().all(|show| {
            show.diagnostics
                .iter()
                .any(|note| note.kind == DiagnosticKind::NameCollision)
        }));
        let error = data.shows_named("Canción").expect_err("nombre ambiguo");
        let StoreError::AmbiguousName { kind, paths, .. } = error else {
            panic!("se esperaba AmbiguousName");
        };
        assert_eq!(kind, EntryKind::Show);
        assert_eq!(paths.len(), 2);
        assert!(paths.iter().any(|path| path.as_str().ends_with(nfc)));
        assert!(paths.iter().any(|path| path.as_str().ends_with(&nfd)));
        let consulta_nfd: String = "Canción".nfd().collect();
        assert!(matches!(
            data.shows_named(&consulta_nfd),
            Err(StoreError::AmbiguousName { .. })
        ));
        assert_eq!(data.shows_named("NFC").expect("nombre único").len(), 1);
        assert!(data.read_show(&ShowId::new("nfc").expect("id")).is_ok());
        assert!(data.read_show(&ShowId::new("nfd").expect("id")).is_ok());
        assert_eq!(
            std::fs::read(paths::path_for_os(&shows.join(nfc))).expect("nfc"),
            bytes_nfc
        );
        assert_eq!(
            std::fs::read(paths::path_for_os(&shows.join(&nfd))).expect("nfd"),
            bytes_nfd
        );
    }

    /// Igual que el show: en APFS `Ñandú.fsb` en NFC y en NFD es un solo archivo.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn biblias_nfc_y_nfd_son_colision() {
        let (_dir, root) = temp_root("biblias");
        let bibles = root.join(BIBLES_FOLDER);
        let nfd: String = "Ñandú".nfd().collect::<String>() + ".fsb";
        write_bytes(
            &bibles.join("Ñandú.fsb"),
            br#"["b1",{"name":"Uno","books":[]}]"#,
        );
        write_bytes(&bibles.join(&nfd), br#"["b2",{"name":"Dos","books":[]}]"#);
        let data = open_root(&root).expect("la colisión no corta la carpeta");
        assert_eq!(data.list_bibles().len(), 2);
        assert!(data.list_bibles().iter().all(|bible| {
            bible
                .diagnostics
                .iter()
                .any(|note| note.kind == DiagnosticKind::NameCollision)
        }));
        let error = data.bibles_named("Ñandú").expect_err("nombre ambiguo");
        let StoreError::AmbiguousName { kind, paths, .. } = error else {
            panic!("se esperaba AmbiguousName de biblias");
        };
        assert_eq!(kind, EntryKind::Bible);
        assert_eq!(paths.len(), 2);
        assert_eq!(data.bibles_named("Uno").expect("nombre único").len(), 1);
    }

    /// macOS rechaza el nombre (`EILSEQ`, «Illegal byte sequence»).
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn un_nombre_que_no_es_utf8_no_aborta() {
        let (_dir, root) = temp_root("raro");
        let shows = root.join(SHOWS_FOLDER);
        mkdir_all(&shows);
        let mut nombre = OsString::from("Canto");
        nombre.push(OsString::from_vec(vec![0xFF, 0xFE]));
        nombre.push(".show");
        let raro = shows.as_std_path().join(&nombre);
        std::fs::write(&raro, br#"["raro",{"name":"Raro"}]"#).expect("escribir");
        write_bytes(&shows.join("Bien.show"), br#"["bien",{"name":"Bien"}]"#);
        let data = open_root(&root).expect("abrir");
        assert!(data.read_show(&ShowId::new("bien").expect("id")).is_ok());
        assert!(matches!(
            data.read_show(&ShowId::new("raro").expect("id")),
            Err(StoreError::ShowNotFound { .. })
        ));
        assert_eq!(data.non_utf8_paths().len(), 1);
        assert_eq!(data.non_utf8_paths()[0], raro);
        assert_eq!(
            std::fs::read(&raro).expect("bytes"),
            br#"["raro",{"name":"Raro"}]"#
        );
    }

    /// APFS insensible no puede tener `A.show` y `a.show` a la vez.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_show_y_a_show_en_disco() {
        let (_dir, root) = temp_root("caso");
        let shows = root.join(SHOWS_FOLDER);
        write_bytes(&shows.join("A.show"), br#"["A",{"name":"Primero"}]"#);
        write_bytes(&shows.join("a.show"), br#"["a",{"name":"Segundo"}]"#);
        let data = open_root(&root).expect("la colisión no corta la carpeta");
        assert_eq!(data.list_shows().len(), 2);
        for consulta in ["A", "a"] {
            let error = data.shows_named(consulta).expect_err(consulta);
            let StoreError::AmbiguousName { kind, paths, .. } = error else {
                panic!("se esperaba AmbiguousName");
            };
            assert_eq!(kind, EntryKind::Show);
            let names: Vec<&str> = paths.iter().filter_map(|path| path.file_name()).collect();
            assert!(names.contains(&"A.show"));
            assert!(names.contains(&"a.show"));
        }
        assert_eq!(data.shows_named("Primero").expect("único").len(), 1);
        // FreeShow no marca esta colisión: `normalizeFileNameForMatch`
        // (`files.ts:822`) solo se usa en `fileNamesMatch` (`files.ts:819`),
        // y eso solo al buscar un medio perdido (`files.ts:923`). Los dos
        // shows se leen por id. `AmbiguousName` es solo la búsqueda por nombre.
        for id in ["A", "a"] {
            let show_id = ShowId::new(id).expect("id");
            let accesible = {
                let show = data.read_show(&show_id).expect(id);
                assert!(show.error.is_none(), "{id} queda accesible por id");
                show.diagnostics
                    .iter()
                    .any(|note| note.kind == DiagnosticKind::NameCollision)
            };
            assert!(accesible, "{id} avisa la colisión");
            assert!(data.load_show(&show_id).is_ok(), "{id} se carga entero");
        }
    }

    /// `loadShowsCache` (`files.ts:1229`) y `loadShowsAsync` (`files.ts:1311`)
    /// reabren `<tallo>.show`. En ext4 `Canto.SHOW` se lista y no es legible.
    /// `loadShows` (`files.ts:1078-1087`) sí leería el nombre original: es la
    /// excepción, y no es el camino de carga normal.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn show_en_mayusculas_se_lista_y_no_es_legible() {
        let (_dir, root) = temp_root("show-mayus");
        let shows = root.join(SHOWS_FOLDER);
        write_bytes(&shows.join("Canto.SHOW"), br#"["mayus",{"name":"Canto"}]"#);
        write_bytes(&shows.join("Otra.Show"), br#"["mixta",{"name":"Otra"}]"#);
        write_bytes(&shows.join("bien.show"), br#"["bien",{"name":"Bien"}]"#);
        let data = open_root(&root).expect("la mayúscula no tira la carpeta");
        for nombre in ["Canto.SHOW", "Otra.Show"] {
            let show = data
                .list_shows()
                .iter()
                .find(|show| show.file_name == nombre)
                .unwrap_or_else(|| panic!("falta {nombre}"));
            assert!(show.error.is_none(), "{nombre} no es un error de lectura");
            assert!(show.id.is_none());
            assert!(
                show.diagnostics
                    .iter()
                    .any(|note| note.kind == DiagnosticKind::ShowCase),
                "{nombre}: {:?}",
                show.diagnostics
            );
            assert!(
                show.diagnostics.iter().any(|note| {
                    note.message.contains("files.ts:1229") && note.message.contains("files.ts:1311")
                }),
                "{nombre}: {:?}",
                show.diagnostics
            );
        }
        assert!(matches!(
            data.read_show(&ShowId::new("mayus").expect("id")),
            Err(StoreError::ShowNotFound { .. })
        ));
        assert!(matches!(
            data.load_show(&ShowId::new("mixta").expect("id")),
            Err(StoreError::ShowNotFound { .. })
        ));
        assert!(data.load_show(&ShowId::new("bien").expect("id")).is_ok());
        assert_eq!(data.list_shows().len(), 3);
    }

    /// En Windows y en macOS abrir `<tallo>.show` es el mismo archivo que
    /// `Canto.SHOW`. `loadShowsCache` (`files.ts:1229`) lo carga.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn show_en_mayusculas_es_legible() {
        let (_dir, root) = temp_root("show-mayus");
        let shows = root.join(SHOWS_FOLDER);
        write_bytes(&shows.join("Canto.SHOW"), br#"["mayus",{"name":"Canto"}]"#);
        write_bytes(&shows.join("Otra.Show"), br#"["mixta",{"name":"Otra"}]"#);
        let data = open_root(&root).expect("abrir");
        for (nombre, id) in [("Canto.SHOW", "mayus"), ("Otra.Show", "mixta")] {
            let show = data
                .list_shows()
                .iter()
                .find(|show| show.file_name.eq_ignore_ascii_case(nombre))
                .unwrap_or_else(|| panic!("falta {nombre}"));
            assert!(
                show.diagnostics
                    .iter()
                    .all(|note| note.kind != DiagnosticKind::ShowCase),
                "{nombre}: {:?}",
                show.diagnostics
            );
            let leido = data.read_show(&ShowId::new(id).expect("id")).expect(nombre);
            assert!(leido.error.is_none());
            assert!(data.load_show(&ShowId::new(id).expect("id")).is_ok());
        }
    }

    #[test]
    fn el_load_avisa_si_el_archivo_cambio_de_id() {
        let (_dir, root) = temp_root("stale");
        let show = root.join(SHOWS_FOLDER).join("canto.show");
        let bible = root.join(BIBLES_FOLDER).join("libro.fsb");
        write_bytes(&show, br#"["viejo",{"name":"Canto"}]"#);
        write_bytes(&bible, br#"["b1",{"name":"Texto","books":[]}]"#);
        let data = open_root(&root).expect("abrir");
        write_bytes(&show, br#"["nuevo",{"name":"Canto"}]"#);
        write_bytes(&bible, br#"["b2",{"name":"Texto","books":[]}]"#);
        let show_error = data
            .load_show(&ShowId::new("viejo").expect("id"))
            .expect_err("show");
        let StoreError::Stale {
            expected,
            found,
            path,
        } = show_error
        else {
            panic!("se esperaba Stale, llegó {show_error}");
        };
        assert_eq!(expected, "viejo");
        assert_eq!(found, "nuevo");
        assert!(path.as_str().ends_with("canto.show"));
        let bible_error = data.load_bible("b1").expect_err("biblia");
        let StoreError::Stale {
            expected,
            found,
            path,
        } = bible_error
        else {
            panic!("se esperaba Stale, llegó {bible_error}");
        };
        assert_eq!(expected, "b1");
        assert_eq!(found, "b2");
        assert!(path.as_str().ends_with("libro.fsb"));
    }

    #[test]
    fn un_name_con_surrogate_suelto_conserva_el_id() {
        let (_dir, root) = temp_root("surrogate");
        write_bytes(
            &root.join(SHOWS_FOLDER).join("canto.show"),
            br#"["queda",{"name":"Alabanza \uD800"}]"#,
        );
        let data = open_root(&root).expect("abrir");
        let show = data
            .read_show(&ShowId::new("queda").expect("id"))
            .expect("el id no se tira");
        assert_eq!(show.name.as_deref(), Some("canto"));
        assert!(show.error.is_none());
        assert!(
            show.diagnostics
                .iter()
                .any(|note| note.kind == DiagnosticKind::NameFallback)
        );
        assert!(matches!(
            data.load_show(&ShowId::new("queda").expect("id")),
            Err(StoreError::ShowLoad { .. })
        ));
    }

    #[test]
    fn un_archivo_mas_grande_que_el_tope_no_tira_la_carpeta() {
        let (_dir, root) = temp_root("grande");
        let shows = root.join(SHOWS_FOLDER);
        let grande = shows.join("grande.show");
        write_bytes(&grande, b"");
        let archivo = std::fs::OpenOptions::new()
            .write(true)
            .open(paths::path_for_os(&grande))
            .expect("abrir");
        archivo
            .set_len(crate::MAX_DOCUMENT_BYTES + 1)
            .expect("sparse");
        drop(archivo);
        write_bytes(&shows.join("chico.show"), br#"["chico",{"name":"Chico"}]"#);
        let data = open_root(&root).expect("el tope no tira la carpeta");
        let registro = data
            .list_shows()
            .iter()
            .find(|show| show.file_name == "grande.show")
            .expect("listado");
        let Some(FileFailure::TooLarge { len, limit }) = &registro.error else {
            panic!("se esperaba TooLarge, llegó {:?}", registro.error);
        };
        assert!(*len > *limit);
        assert_eq!(*limit, crate::MAX_DOCUMENT_BYTES);
        assert!(registro.id.is_none());
        assert!(data.load_show(&ShowId::new("chico").expect("id")).is_ok());
    }

    /// `readBiblesFolder` (`responsesMain.ts:338-345`) lista `notas.txt`.
    /// `loadScripture` nunca lo abre. Acá no es una biblia.
    #[test]
    fn un_archivo_sin_fsb_no_es_biblia() {
        let (_dir, root) = temp_root("no-fsb");
        let bibles = root.join(BIBLES_FOLDER);
        write_bytes(&bibles.join("notas.txt"), b"no es fsb");
        write_bytes(
            &bibles.join("Libro.fsb"),
            br#"["ok",{"name":"Ok","books":[]}]"#,
        );
        let data = open_root(&root).expect("abrir");
        assert_eq!(data.list_bibles().len(), 1);
        assert_eq!(data.list_bibles()[0].file_name, "Libro.fsb");
        assert!(data.read_bible("ok").expect("índice").error.is_none());
        assert!(
            data.load_bible("ok")
                .expect("árbol")
                .file
                .bible()
                .as_valid()
                .is_some()
        );
    }

    /// `Libro.FSB` entra en `readBiblesFolder` (`responsesMain.ts:340-343`).
    /// `loadScripture` abre `Libro.fsb` (`responsesMain.ts:313`). En ext4
    /// no es el mismo archivo: se lista y no es legible.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn fsb_en_mayusculas_se_lista_y_no_es_legible() {
        let (_dir, root) = temp_root("fsb-mayus");
        let bibles = root.join(BIBLES_FOLDER);
        write_bytes(
            &bibles.join("Libro.FSB"),
            br#"["mayus",{"name":"Mayus","books":[]}]"#,
        );
        write_bytes(
            &bibles.join("Otra.Fsb"),
            br#"["mixta",{"name":"Mixta","books":[]}]"#,
        );
        write_bytes(
            &bibles.join("bien.fsb"),
            br#"["bien",{"name":"Bien","books":[]}]"#,
        );
        let data = open_root(&root).expect("la mayúscula no tira la carpeta");
        for nombre in ["Libro.FSB", "Otra.Fsb"] {
            let biblia = data
                .list_bibles()
                .iter()
                .find(|bible| bible.file_name == nombre)
                .unwrap_or_else(|| panic!("falta {nombre}"));
            assert!(biblia.error.is_none(), "{nombre} no es un error de lectura");
            assert!(biblia.id.is_none());
            assert!(
                biblia
                    .diagnostics
                    .iter()
                    .any(|note| note.kind == DiagnosticKind::ScriptureCase),
                "{nombre}: {:?}",
                biblia.diagnostics
            );
        }
        assert!(matches!(
            data.read_bible("mayus"),
            Err(StoreError::BibleNotFound { .. })
        ));
        assert!(matches!(
            data.read_bible("mixta"),
            Err(StoreError::BibleNotFound { .. })
        ));
        let bien = data.read_bible("bien").expect("minúsculas");
        assert!(bien.error.is_none());
        assert!(data.load_bible("bien").is_ok());
        assert_eq!(data.list_bibles().len(), 3);
    }

    /// En Windows y en macOS abrir `<tallo>.fsb` es el mismo archivo que
    /// `Libro.FSB`. `loadScripture` (`responsesMain.ts:313`) lo carga.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn fsb_en_mayusculas_es_legible() {
        let (_dir, root) = temp_root("fsb-mayus");
        let bibles = root.join(BIBLES_FOLDER);
        write_bytes(
            &bibles.join("Libro.FSB"),
            br#"["mayus",{"name":"Mayus","books":[]}]"#,
        );
        write_bytes(
            &bibles.join("Otra.Fsb"),
            br#"["mixta",{"name":"Mixta","books":[]}]"#,
        );
        let data = open_root(&root).expect("abrir");
        for (nombre, id) in [("Libro.FSB", "mayus"), ("Otra.Fsb", "mixta")] {
            let biblia = data
                .list_bibles()
                .iter()
                .find(|bible| bible.file_name.eq_ignore_ascii_case(nombre))
                .unwrap_or_else(|| panic!("falta {nombre}"));
            assert!(
                biblia
                    .diagnostics
                    .iter()
                    .all(|note| note.kind != DiagnosticKind::ScriptureCase),
                "{nombre}: {:?}",
                biblia.diagnostics
            );
            let leida = data.read_bible(id).expect(nombre);
            assert!(leida.error.is_none());
            assert!(data.load_bible(id).is_ok());
        }
    }

    #[test]
    fn el_mismo_name_de_json_no_es_colision_de_archivo() {
        let (_dir, root) = temp_root("mismo-nombre");
        let shows = root.join(SHOWS_FOLDER);
        write_bytes(&shows.join("uno.show"), br#"["u1",{"name":"Canto"}]"#);
        write_bytes(&shows.join("dos.show"), br#"["u2",{"name":"Canto"}]"#);
        let data = open_root(&root).expect("abrir");
        let encontrados = data.shows_named("Canto").expect("los dos");
        assert_eq!(encontrados.len(), 2);
        assert!(encontrados.iter().all(|show| {
            show.diagnostics
                .iter()
                .all(|note| note.kind != DiagnosticKind::NameCollision)
        }));
    }

    #[test]
    fn la_tilde_no_es_el_home() {
        let error = open_root(Utf8Path::new("~/ih-store-no-expandir-674e")).expect_err("no existe");
        let StoreError::NotFound { path } = error else {
            panic!("se esperaba NotFound");
        };
        assert!(
            path.components()
                .any(|component| component.as_os_str() == "~"),
            "el path no tiene que expandir la tilde: {path}"
        );
        assert!(path.as_str().ends_with("ih-store-no-expandir-674e"));
    }

    #[test]
    fn el_indice_se_queda_con_el_ultimo_name() {
        let (_dir, root) = temp_root("ultimo-name");
        write_bytes(
            &root.join(SHOWS_FOLDER).join("canto.show"),
            br#"["id",{"name":"Primero","slides":{"a":{"name":"anidado"}},"name":"Segundo"}]"#,
        );
        write_bytes(
            &root.join(BIBLES_FOLDER).join("libro.fsb"),
            br#"["b1",{"name":"Uno","name":"Dos","books":[{"name":"Genesis"}]}]"#,
        );
        write_bytes(
            &root.join(BIBLES_FOLDER).join("tarde.fsb"),
            br#"["b2",{"name":"Uno","books":[{"name":"Genesis"}],"name":"Tarde"}]"#,
        );
        let data = open_root(&root).expect("abrir");
        let show = data
            .read_show(&ShowId::new("id").expect("id"))
            .expect("show");
        assert_eq!(show.name.as_deref(), Some("Segundo"));
        assert!(show.error.is_none());
        assert!(show.diagnostics.is_empty());
        let biblia = data.read_bible("b1").expect("biblia");
        assert_eq!(biblia.name.as_deref(), Some("Dos"));
        assert!(biblia.error.is_none());
        let tarde = data.read_bible("b2").expect("después de books");
        assert_eq!(tarde.name.as_deref(), Some("Uno"));
        let cargada = data.load_bible("b2").expect("load");
        assert_eq!(
            cargada
                .file
                .bible()
                .as_valid()
                .expect("biblia")
                .name
                .typed()
                .map(String::as_str),
            Some("Tarde"),
            "load_bible se queda con el último name; el índice, con el de antes de books"
        );
        write_bytes(
            &root.join(BIBLES_FOLDER).join("tardia.fsb"),
            br#"["b3",{"copyright":"x","books":[],"name":"Tardia"}]"#,
        );
        let data = open_root(&root).expect("reabrir");
        let tardia = data.read_bible("b3").expect("sin name antes de books");
        assert_eq!(tardia.name.as_deref(), Some("tardia"));
        let cargada = data.load_bible("b3").expect("load tardia");
        assert_eq!(
            cargada
                .file
                .bible()
                .as_valid()
                .expect("biblia")
                .name
                .typed()
                .map(String::as_str),
            Some("Tardia")
        );
    }

    #[test]
    fn un_name_vacio_no_deja_el_tallo() {
        let (_dir, root) = temp_root("name-vacio");
        write_bytes(
            &root.join(SHOWS_FOLDER).join("canto.show"),
            br#"["id",{"name":"","slides":{"a":{"name":"anidado"}},"name":"Real"}]"#,
        );
        let data = open_root(&root).expect("abrir");
        let show = data.read_show(&ShowId::new("id").expect("id")).expect("id");
        assert_eq!(show.name.as_deref(), Some("Real"));
        assert_eq!(show.file_name, "canto.show");
        assert!(show.error.is_none());
        assert!(show.diagnostics.is_empty());
    }

    #[test]
    fn un_name_vacio_al_final_gana_y_el_indice_usa_el_tallo() {
        let (_dir, root) = temp_root("name-vacio-final");
        write_bytes(
            &root.join(SHOWS_FOLDER).join("canto.show"),
            br#"["id",{"name":"Real","slides":{"a":{"name":"anidado"}},"name":""}]"#,
        );
        let data = open_root(&root).expect("abrir");
        let show = data.read_show(&ShowId::new("id").expect("id")).expect("id");
        assert_eq!(show.name.as_deref(), Some("canto"));
        assert!(show.error.is_none());
        assert!(show.diagnostics.is_empty());
        let cargado = data
            .load_show(&ShowId::new("id").expect("id"))
            .expect("load");
        assert_eq!(
            cargado.file.show.name.typed().map(String::as_str),
            Some(""),
            "JSON.parse se queda con el vacío; el índice usa el tallo"
        );
    }

    #[test]
    fn un_corte_entre_dos_name_lista_el_primero_y_load_falla() {
        let (_dir, root) = temp_root("corte-name");
        write_bytes(
            &root.join(SHOWS_FOLDER).join("canto.show"),
            br#"["id",{"name":"Primero","name":"#,
        );
        let data = open_root(&root).expect("abrir");
        let show = data.read_show(&ShowId::new("id").expect("id")).expect("id");
        assert_eq!(show.name.as_deref(), Some("Primero"));
        assert!(show.error.is_none());
        assert!(matches!(
            data.load_show(&ShowId::new("id").expect("id")),
            Err(StoreError::ShowLoad { .. })
        ));
    }

    fn con_bom(json: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(json);
        bytes
    }

    #[test]
    fn un_show_con_bom_se_lista_y_no_se_carga() {
        let (_dir, root) = temp_root("bom-show");
        let shows = root.join(SHOWS_FOLDER);
        let path = shows.join("canto.show");
        write_bytes(
            &path,
            &con_bom(br#"["bom",{"name":"Canto","slides":{"a":{"name":"anidado"}}}]"#),
        );
        write_bytes(&shows.join("otro.show"), br#"["otro",{"name":"Otro"}]"#);
        let data = open_root(&root).expect("el BOM no tira la carpeta");
        let show = data
            .list_shows()
            .iter()
            .find(|show| show.file_name == "canto.show")
            .expect("listado");
        assert!(show.id.is_none());
        assert!(show.error.is_none());
        assert_eq!(show.name.as_deref(), Some("canto"));
        assert!(
            show.diagnostics.iter().any(|note| {
                note.kind == DiagnosticKind::LeadingBom && note.message.contains("files.ts:1377")
            }),
            "{:?}",
            show.diagnostics
        );
        assert!(matches!(
            data.load_show(&ShowId::new("bom").expect("id")),
            Err(StoreError::ShowNotFound { .. })
        ));
        assert!(data.load_show(&ShowId::new("otro").expect("id")).is_ok());
        let bytes = std::fs::read(path.as_std_path()).expect("bytes");
        assert!(
            parse_show_compat(&bytes).is_ok(),
            "ih-model quita el BOM; el store no usa ese atajo"
        );
    }

    #[test]
    fn un_fsb_con_bom_se_lista_y_no_se_carga() {
        let (_dir, root) = temp_root("bom-fsb");
        let bibles = root.join(BIBLES_FOLDER);
        let path = bibles.join("libro.fsb");
        write_bytes(&path, &con_bom(br#"["bom",{"name":"Texto","books":[]}]"#));
        write_bytes(
            &bibles.join("otra.fsb"),
            br#"["otra",{"name":"Otra","books":[]}]"#,
        );
        let data = open_root(&root).expect("el BOM no tira la carpeta");
        let biblia = data
            .list_bibles()
            .iter()
            .find(|bible| bible.file_name == "libro.fsb")
            .expect("listada");
        assert!(biblia.id.is_none());
        assert!(biblia.error.is_none());
        assert_eq!(biblia.name.as_deref(), Some("libro"));
        assert!(
            biblia.diagnostics.iter().any(|note| {
                note.kind == DiagnosticKind::LeadingBom
                    && note.message.contains("files.ts:1377")
                    && note.message.contains("loadFile")
            }),
            "{:?}",
            biblia.diagnostics
        );
        assert!(matches!(
            data.load_bible("bom"),
            Err(StoreError::BibleNotFound { .. })
        ));
        assert!(data.load_bible("otra").is_ok());
        let bytes = std::fs::read(path.as_std_path()).expect("bytes");
        assert!(
            parse_bible(&bytes).is_ok(),
            "ih-model quita el BOM; el store no usa ese atajo"
        );
    }

    #[test]
    fn si_el_archivo_gana_un_bom_el_load_no_lo_parsea() {
        let (_dir, root) = temp_root("bom-despues");
        let show = root.join(SHOWS_FOLDER).join("canto.show");
        let bible = root.join(BIBLES_FOLDER).join("libro.fsb");
        write_bytes(&show, br#"["viejo",{"name":"Canto"}]"#);
        write_bytes(&bible, br#"["b1",{"name":"Texto","books":[]}]"#);
        let data = open_root(&root).expect("abrir");
        write_bytes(&show, &con_bom(br#"["viejo",{"name":"Canto"}]"#));
        write_bytes(&bible, &con_bom(br#"["b1",{"name":"Texto","books":[]}]"#));
        let show_error = data
            .load_show(&ShowId::new("viejo").expect("id"))
            .expect_err("show");
        let StoreError::ShowLoad { failure, .. } = show_error else {
            panic!("se esperaba ShowLoad, llegó {show_error}");
        };
        let FileFailure::Parse(ParseError::Encoding { message, .. }) = failure else {
            panic!("se esperaba Encoding, llegó {failure}");
        };
        assert!(message.contains("files.ts:1377"), "{message}");
        let bytes = std::fs::read(show.as_std_path()).expect("bytes");
        assert!(parse_show_compat(&bytes).is_ok());
        let bible_error = data.load_bible("b1").expect_err("biblia");
        assert!(matches!(bible_error, StoreError::BibleLoad { .. }));
        let bytes = std::fs::read(bible.as_std_path()).expect("bytes");
        assert!(parse_bible(&bytes).is_ok());
    }
}
