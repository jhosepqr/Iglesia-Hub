//! Escritura de archivos existentes de FreeShow (ChurchApps, GPL-3.0).
//!
//! Origen: `save.ts:46,83` (`storeData`, `saveShow`), `store.ts:30,188`
//! (`storeFilesData`, `safeStoreSet`) y `utils/files.ts:166` (`writeFile`).
//! `backup.ts:12` coordina backups después del guardado y queda en su flujo propio.

use crate::paths::{path_for_os, read_shared};
use crate::{CONFIG_FOLDER, DataRoot, FileFailure, MAX_DOCUMENT_BYTES, ShowId, StoreError};
use camino::{Utf8Path, Utf8PathBuf};
use ih_model::{
    ParseError, ProjectFile, Settings, ShowFile, SyncedSettings, format_freeshow_edit,
    parse_projects, parse_settings, parse_show, parse_synced_settings, write_projects,
    write_settings, write_show, write_synced_settings,
};
use sha2::{Digest, Sha256};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, SystemTime};

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error(transparent)]
    Store(#[from] Box<StoreError>),
    #[error(transparent)]
    Parse(#[from] ParseError),
    #[error("no se pudo leer {path}: {failure:?}")]
    Read {
        path: Utf8PathBuf,
        failure: FileFailure,
    },
    #[error("{0} cambió desde que se abrió")]
    Conflict(Utf8PathBuf),
    #[error("{0} debe ser un archivo regular")]
    NotRegular(Utf8PathBuf),
    #[error("el id del show debe seguir siendo {0}")]
    ChangedId(String),
    #[error("el nombre del show cambió; requiere un renombrado")]
    ChangedName,
    #[error("nombre de show inválido: {0}")]
    InvalidShowName(String),
    #[error("ya existe otro show en {0}")]
    DestinationExists(Utf8PathBuf),
    #[error(
        "no se pudo retirar {original} tras publicar {destination}: {source}. Tampoco se pudo revertir: {rollback}"
    )]
    RenameRollback {
        original: Utf8PathBuf,
        destination: Utf8PathBuf,
        source: io::Error,
        rollback: io::Error,
    },
    #[error("el documento supera el tamaño máximo de {MAX_DOCUMENT_BYTES} bytes")]
    TooLarge,
    #[error("el archivo {path} sigue bloqueado: {source}")]
    SharingViolation {
        path: Utf8PathBuf,
        source: io::Error,
    },
    #[error("no se pudo guardar {path}: {source}")]
    Io {
        path: Utf8PathBuf,
        source: io::Error,
    },
    #[error("no se pudo determinar la carpeta de caché para los locks de guardado")]
    CacheUnavailable,
    #[error("se reemplazó {path}, pero no se pudo sincronizar su carpeta: {source}")]
    DirectorySync {
        path: Utf8PathBuf,
        source: io::Error,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    Unchanged,
    Written,
}

type ValidateEdit<T> = fn(&T, &T) -> Result<(), SaveError>;

/// Sesión para actualizar un archivo existente. Conserva la base de la
/// lectura y serializa los reemplazos de Iglesia Hub por ruta.
///
/// Cerrá FreeShow antes de editar la misma carpeta. FreeShow no usa estos
/// locks y puede escribir entre la última comprobación y el reemplazo.
pub struct DocumentEdit<T> {
    path: Utf8PathBuf,
    baseline: Baseline,
    parse: fn(&[u8]) -> Result<T, ParseError>,
    serialize: fn(&T) -> Result<Vec<u8>, ParseError>,
    validate_edit: Option<ValidateEdit<T>>,
    indented: bool,
    pub value: T,
}

impl DataRoot {
    /// Actualiza la ruta de origen indexada. FreeShow deriva el destino de
    /// `name || id` al guardar. El cambio de nombre usa un flujo separado.
    /// Ante IDs duplicados se devuelve `StoreError::DuplicateShowId`.
    pub fn edit_show(&self, id: &ShowId) -> Result<DocumentEdit<ShowFile>, SaveError> {
        let record = self.read_show(id).map_err(Box::new)?;
        let mut edit = DocumentEdit::open(&record.path, parse_show, write_show, false)?;
        if edit.value.id != id.as_str() {
            return Err(SaveError::Conflict(record.path.clone()));
        }
        edit.validate_edit = Some(validate_show);
        Ok(edit)
    }

    pub fn edit_projects(&self) -> Result<DocumentEdit<ProjectFile>, SaveError> {
        let path = self.path().join(CONFIG_FOLDER).join("projects.json");
        DocumentEdit::open(
            &path,
            |bytes| Ok(parse_projects(bytes)?.value),
            write_projects,
            true,
        )
    }

    pub fn edit_synced_settings(&self) -> Result<DocumentEdit<SyncedSettings>, SaveError> {
        let path = self.path().join(CONFIG_FOLDER).join("settings_synced.json");
        DocumentEdit::open(
            &path,
            |bytes| Ok(parse_synced_settings(bytes)?.value),
            write_synced_settings,
            true,
        )
    }

    /// Ajustes locales cuando la raíz abierta es también la carpeta de usuario.
    pub fn edit_settings(&self) -> Result<DocumentEdit<Settings>, SaveError> {
        let path = self.path().join("settings.json");
        DocumentEdit::open(
            &path,
            |bytes| Ok(parse_settings(bytes)?.value),
            write_settings,
            true,
        )
    }
}

fn validate_show(previous: &ShowFile, current: &ShowFile) -> Result<(), SaveError> {
    if previous.id != current.id {
        return Err(SaveError::ChangedId(previous.id.clone()));
    }
    if previous.show.name != current.show.name {
        return Err(SaveError::ChangedName);
    }
    Ok(())
}

impl<T: PartialEq> DocumentEdit<T> {
    fn open(
        path: &Utf8Path,
        parse: fn(&[u8]) -> Result<T, ParseError>,
        serialize: fn(&T) -> Result<Vec<u8>, ParseError>,
        indented: bool,
    ) -> Result<Self, SaveError> {
        regular_metadata(path, &path_for_os(path))?;
        let os_path =
            dunce::canonicalize(path_for_os(path)).map_err(|error| io_error(path, error))?;
        let path = crate::paths::utf8_buf(os_path).map_err(Box::new)?;
        let baseline = Baseline::read(&path)?;
        let value = parse(&baseline.bytes)?;
        Ok(Self {
            path,
            baseline,
            parse,
            serialize,
            validate_edit: None,
            indented,
            value,
        })
    }

    pub fn path(&self) -> &Utf8Path {
        &self.path
    }

    pub fn save(&mut self) -> Result<SaveOutcome, SaveError> {
        self.save_before_replace(|| Ok(()))
    }

    // Punto de inyección para probar una interrupción después de sync_all.
    fn save_before_replace(
        &mut self,
        before_replace: impl FnOnce() -> io::Result<()>,
    ) -> Result<SaveOutcome, SaveError> {
        let original = (self.parse)(&self.baseline.bytes)?;
        if let Some(validate) = self.validate_edit {
            validate(&original, &self.value)?;
        }
        // El no-op conserva también sangría, orden de claves y fin de línea.
        if original == self.value {
            self.baseline.verify(&self.path)?;
            return Ok(SaveOutcome::Unchanged);
        }
        drop(original);
        let bytes = self.serialize_value(&self.value)?;
        if bytes == self.baseline.bytes {
            self.baseline.verify(&self.path)?;
            return Ok(SaveOutcome::Unchanged);
        }

        let path = path_for_os(&self.path);
        let parent = path
            .parent()
            .ok_or_else(|| SaveError::NotRegular(self.path.clone()))?;
        let _lock = lock_document(&self.path)?;
        self.baseline.verify(&self.path)?;
        let mut temp = prepare_replacement(&self.path, parent, &bytes)?;
        before_replace().map_err(|error| io_error(&self.path, error))?;

        let mut backoff = [20, 40, 80, 160, 320, 500, 500].into_iter();
        loop {
            self.baseline.verify(&self.path)?;
            match temp.persist(&path) {
                Ok(file) => {
                    // Windows puede actualizar la fecha al cerrar el último handle de escritura.
                    drop(file);
                    self.set_baseline(bytes);
                    sync_directory(&self.path, parent)?;
                    return Ok(SaveOutcome::Written);
                }
                Err(error) => {
                    let Some(delay) = backoff.next().filter(|_| should_retry(&error.error)) else {
                        return Err(replace_error(&self.path, error.error));
                    };
                    temp = error.file;
                    std::thread::sleep(Duration::from_millis(delay));
                }
            }
        }
    }

    fn serialize_value(&self, value: &T) -> Result<Vec<u8>, SaveError> {
        let serialized = (self.serialize)(value)?;
        let bytes = format_freeshow_edit(&self.baseline.bytes, &serialized, self.indented)?;
        if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err(SaveError::TooLarge);
        }
        Ok(bytes)
    }

    fn set_baseline(&mut self, bytes: Vec<u8>) {
        self.baseline.bytes = bytes;
        // Windows puede actualizar la fecha al cerrar el último handle de escritura.
        self.baseline.modified = fs::metadata(path_for_os(&self.path))
            .and_then(|metadata| metadata.modified())
            .ok();
    }
}

fn prepare_replacement(
    path: &Utf8Path,
    parent: &Path,
    bytes: &[u8],
) -> Result<tempfile::NamedTempFile, SaveError> {
    let permissions = regular_metadata(path, &path_for_os(path))?.permissions();
    let mut temp = tempfile::Builder::new()
        .prefix(".ih-save.tmp-")
        .tempfile_in(parent)
        .map_err(|error| io_error(path, error))?;
    temp.as_file()
        .lock()
        .map_err(|error| io_error(path, error))?;
    temp.write_all(bytes)
        .map_err(|error| io_error(path, error))?;
    temp.as_file()
        .set_permissions(permissions)
        .map_err(|error| io_error(path, error))?;
    temp.as_file()
        .sync_all()
        .map_err(|error| io_error(path, error))?;
    Ok(temp)
}

impl DocumentEdit<ShowFile> {
    /// `save.ts:76-86` y `utils/shows.ts:13-20`: destino `(name || id).show`.
    /// Publica primero el archivo completo y retira el anterior. Si no se
    /// puede retirar el anterior revierte el destino recién publicado.
    pub fn rename(&mut self, name: &str, value: ShowFile) -> Result<Utf8PathBuf, SaveError> {
        let original = parse_show(&self.baseline.bytes)?;
        if original.id != value.id {
            return Err(SaveError::ChangedId(original.id));
        }
        let stored_name = value.show.name.typed().map(String::as_str).unwrap_or("");
        if stored_name != name {
            return Err(SaveError::ChangedName);
        }
        let stem = if name.is_empty() {
            value.id.as_str()
        } else {
            name
        };
        let filename = show_filename(stem)?;
        let parent = self
            .path
            .parent()
            .ok_or_else(|| SaveError::NotRegular(self.path.clone()))?
            .to_owned();
        let destination = parent.join(&filename);
        let (first, second) = if self.path <= destination {
            (&self.path, &destination)
        } else {
            (&destination, &self.path)
        };
        let _first = lock_document(first)?;
        let _second = (first != second)
            .then(|| lock_document(second))
            .transpose()?;
        self.baseline.verify(&self.path)?;
        let alias = check_rename_collision(&self.path, &destination)?;
        let bytes = self.serialize_value(&value)?;
        if destination == self.path && bytes == self.baseline.bytes {
            return Ok(destination);
        }
        let temp = prepare_replacement(&self.path, &path_for_os(&parent), &bytes)?;
        self.baseline.verify(&self.path)?;
        let source_os = path_for_os(&self.path);
        let destination_os = path_for_os(&destination);
        if alias && self.path != destination {
            // En NTFS esta operación cambia la grafía de la misma entrada.
            fs::rename(&source_os, &destination_os)
                .map_err(|error| replace_error(&self.path, error))?;
        }
        if alias {
            match temp.persist(&destination_os) {
                Ok(file) => drop(file),
                Err(error) => {
                    if self.path != destination
                        && let Err(rollback) = fs::rename(&destination_os, &source_os)
                    {
                        return Err(SaveError::RenameRollback {
                            original: self.path.clone(),
                            destination: destination.clone(),
                            source: error.error,
                            rollback,
                        });
                    }
                    return Err(replace_error(&destination, error.error));
                }
            }
        } else {
            let file = temp.persist_noclobber(&destination_os).map_err(|error| {
                if error.error.kind() == io::ErrorKind::AlreadyExists {
                    SaveError::DestinationExists(destination.clone())
                } else {
                    replace_error(&destination, error.error)
                }
            })?;
            drop(file);
            if let Err(source) = self.baseline.verify(&self.path).and_then(|_| {
                fs::remove_file(&source_os).map_err(|error| replace_error(&self.path, error))
            }) {
                remove_published_copy(&destination, &bytes).map_err(|rollback| {
                    SaveError::RenameRollback {
                        original: self.path.clone(),
                        destination: destination.clone(),
                        source: io::Error::other(source.to_string()),
                        rollback,
                    }
                })?;
                return Err(source);
            }
        }
        self.path = destination.clone();
        self.value = value;
        self.set_baseline(bytes);
        sync_directory(&self.path, &path_for_os(&parent))?;
        Ok(destination)
    }
}

fn remove_published_copy(path: &Utf8Path, expected: &[u8]) -> io::Result<()> {
    let current = read_shared(path).map_err(|error| io::Error::other(format!("{error:?}")))?;
    if current != expected {
        return Err(io::Error::other(
            "otro escritor modificó el destino del rename",
        ));
    }
    fs::remove_file(path_for_os(path))
}

fn show_filename(stem: &str) -> Result<String, SaveError> {
    let initial = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(
        initial.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        initial.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if stem.is_empty()
        || reserved
        || stem.ends_with([' ', '.'])
        || stem
            .chars()
            .any(|ch| ch.is_control() || "<>:\"/\\|?*".contains(ch))
    {
        return Err(SaveError::InvalidShowName(stem.to_owned()));
    }
    Ok(format!("{stem}.show"))
}

fn check_rename_collision(source: &Utf8Path, destination: &Utf8Path) -> Result<bool, SaveError> {
    let name = destination
        .file_name()
        .ok_or_else(|| SaveError::NotRegular(destination.to_owned()))?;
    let parent = destination
        .parent()
        .ok_or_else(|| SaveError::NotRegular(destination.to_owned()))?;
    let key = crate::scan::collision_key(name);
    let entries = fs::read_dir(path_for_os(parent)).map_err(|error| io_error(parent, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| io_error(parent, error))?;
        let filename = entry.file_name();
        if filename.to_str().is_some_and(|name| {
            Some(name) != source.file_name() && crate::scan::collision_key(name) == key
        }) {
            return Err(SaveError::DestinationExists(destination.to_owned()));
        }
    }
    match dunce::canonicalize(path_for_os(destination)) {
        Ok(actual) if actual == source.as_std_path() => Ok(true),
        Ok(_) => Err(SaveError::DestinationExists(destination.to_owned())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(io_error(destination, error)),
    }
}

struct Baseline {
    bytes: Vec<u8>,
    modified: Option<SystemTime>,
}

impl Baseline {
    fn read(path: &Utf8Path) -> Result<Self, SaveError> {
        let os = path_for_os(path);
        let last_modified = || Ok::<_, SaveError>(regular_metadata(path, &os)?.modified().ok());
        let modified = last_modified()?;
        let bytes = read_shared(path).map_err(|failure| SaveError::Read {
            path: path.to_owned(),
            failure,
        })?;
        let after = last_modified()?;
        if timestamps_differ(modified, after) {
            return Err(SaveError::Conflict(path.to_owned()));
        }
        Ok(Self {
            bytes,
            modified: modified.zip(after).map(|(_, time)| time),
        })
    }

    fn verify(&self, path: &Utf8Path) -> Result<(), SaveError> {
        match Self::read(path) {
            Ok(current)
                if self.bytes == current.bytes
                    && !timestamps_differ(self.modified, current.modified) =>
            {
                Ok(())
            }
            Ok(_) => Err(SaveError::Conflict(path.to_owned())),
            Err(SaveError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
                Err(SaveError::Conflict(path.to_owned()))
            }
            Err(error) => Err(error),
        }
    }
}

fn timestamps_differ(first: Option<SystemTime>, second: Option<SystemTime>) -> bool {
    first
        .zip(second)
        .is_some_and(|(first, second)| first != second)
}

fn regular_metadata(path: &Utf8Path, os: &Path) -> Result<Metadata, SaveError> {
    let metadata = fs::symlink_metadata(os).map_err(|error| io_error(path, error))?;
    if !metadata.is_file() || is_reparse_point(&metadata) {
        return Err(SaveError::NotRegular(path.to_owned()));
    }
    Ok(metadata)
}

#[cfg(windows)]
pub(crate) fn is_reparse_point(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
pub(crate) fn is_reparse_point(_: &Metadata) -> bool {
    false
}

fn lock_document(path: &Utf8Path) -> Result<File, SaveError> {
    let cache = dirs::cache_dir().ok_or(SaveError::CacheUnavailable)?;
    let directory = cache.join("iglesia-hub").join("locks");
    fs::create_dir_all(&directory).map_err(|error| io_error(path, error))?;
    let digest = Sha256::digest(path.as_str().as_bytes());
    let key = digest
        .as_slice()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let lock_path = directory.join(format!("{key}.lock"));
    match fs::symlink_metadata(&lock_path) {
        Ok(metadata) if !metadata.is_file() || is_reparse_point(&metadata) => {
            return Err(SaveError::NotRegular(
                crate::paths::utf8_buf(lock_path).map_err(Box::new)?,
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(io_error(path, error)),
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|error| io_error(path, error))?;
    lock.lock().map_err(|error| io_error(path, error))?;
    // Se conserva en caché. Borrarlo permitiría que un escritor que espera
    // y uno que acaba de llegar tomen locks sobre objetos distintos.
    Ok(lock)
}

fn is_sharing_violation(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33 | 1176 | 1177))
}

fn should_retry(error: &io::Error) -> bool {
    cfg!(windows)
        && (error.kind() == io::ErrorKind::PermissionDenied || is_sharing_violation(error))
}

fn replace_error(path: &Utf8Path, source: io::Error) -> SaveError {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // MoveFileExW puede devolver ACCESS_DENIED si otro handle no
        // comparte DELETE. Pedir ese derecho distingue el bloqueo del ACL.
        const ERROR_ACCESS_DENIED: i32 = 5;
        const DELETE: u32 = 0x0001_0000;
        if source.raw_os_error() == Some(ERROR_ACCESS_DENIED)
            && let Err(probe) = OpenOptions::new()
                .access_mode(DELETE)
                .open(path_for_os(path))
            && is_sharing_violation(&probe)
        {
            return io_error(path, probe);
        }
    }
    io_error(path, source)
}

fn io_error(path: &Utf8Path, source: io::Error) -> SaveError {
    let path = path.to_owned();
    if is_sharing_violation(&source) {
        SaveError::SharingViolation { path, source }
    } else {
        SaveError::Io { path, source }
    }
}

#[cfg(unix)]
fn sync_directory(path: &Utf8Path, parent: &Path) -> Result<(), SaveError> {
    File::open(parent)
        .and_then(|file| file.sync_all())
        .map_err(|source| SaveError::DirectorySync {
            path: path.to_owned(),
            source,
        })
}

#[cfg(not(unix))]
fn sync_directory(_: &Utf8Path, _: &Path) -> Result<(), SaveError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_fallo_antes_del_reemplazo_conserva_el_original_y_permite_reintentar() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let shows = root.join(crate::SHOWS_FOLDER);
        fs::create_dir(&shows).unwrap();
        let path = shows.join("Prueba.show");
        let before = br#"["test",{"name":"Prueba","private":false}]"#;
        fs::write(&path, before).unwrap();
        let data = crate::open_root(root).unwrap();
        let mut edit = data.edit_show(&ShowId::new("test").unwrap()).unwrap();
        edit.value.show.private = ih_model::Presence::Value(ih_model::Lenient::Valid(true));
        let result = edit.save_before_replace(|| {
            assert_eq!(fs::read(&path).unwrap(), before);
            assert!(fs::read_dir(&shows).unwrap().any(|entry| {
                entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".ih-save.tmp-")
            }));
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "interrupción simulada",
            ))
        });
        assert!(
            matches!(result, Err(SaveError::Io { source, .. }) if source.kind() == io::ErrorKind::Interrupted)
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(fs::read_dir(&shows).unwrap().all(|entry| {
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".ih-save.tmp-")
        }));
        assert_eq!(edit.save().unwrap(), SaveOutcome::Written);
        assert_eq!(edit.save().unwrap(), SaveOutcome::Unchanged);
    }

    #[test]
    fn detecta_edicion_externa_entre_preparacion_y_reemplazo() {
        let dir = tempfile::tempdir().unwrap();
        let path = Utf8PathBuf::from_path_buf(dir.path().join("settings.json")).unwrap();
        fs::write(&path, b"{\"initialized\":true}").unwrap();
        let data = crate::open_root(path.parent().unwrap()).unwrap();
        let mut edit = data.edit_settings().unwrap();
        edit.value.initialized = ih_model::Presence::Value(ih_model::Lenient::Valid(false));
        let external = b"{\"initialized\":true,\"future\":42}";
        assert!(matches!(
            edit.save_before_replace(|| fs::write(&path, external)),
            Err(SaveError::Conflict(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), external);
    }

    #[test]
    fn el_guardado_funciona_si_no_hay_fecha_de_modificacion() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        fs::write(root.join("settings.json"), b"{}").unwrap();
        let data = crate::open_root(root).unwrap();
        let mut edit = data.edit_settings().unwrap();
        edit.baseline.modified = None;
        edit.value.initialized = ih_model::Presence::Value(ih_model::Lenient::Valid(true));
        assert_eq!(edit.save().unwrap(), SaveOutcome::Written);
        edit.baseline.modified = None;
        assert_eq!(edit.save().unwrap(), SaveOutcome::Unchanged);
        fs::write(root.join("settings.json"), b"{\"initialized\":false}").unwrap();
        assert!(matches!(edit.save(), Err(SaveError::Conflict(_))));
    }

    #[cfg(not(windows))]
    #[test]
    fn un_permiso_denegado_en_unix_no_se_reintenta() {
        assert!(!should_retry(&io::ErrorKind::PermissionDenied.into()));
    }

    #[cfg(windows)]
    #[test]
    fn un_lector_windows_que_bloquea_el_reemplazo_conserva_el_original() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = tempfile::tempdir().unwrap();
        let path = Utf8PathBuf::from_path_buf(dir.path().join("settings.json")).unwrap();
        let before = b"{\"initialized\":true}";
        fs::write(&path, before).unwrap();
        let data = crate::open_root(path.parent().unwrap()).unwrap();
        let mut edit = data.edit_settings().unwrap();
        edit.value.initialized = ih_model::Presence::Value(ih_model::Lenient::Valid(false));

        let outside = OpenOptions::new()
            .read(true)
            .share_mode(0x1 | 0x2)
            .open(&path)
            .unwrap();
        let blocked = edit.save();
        assert!(
            matches!(blocked, Err(SaveError::SharingViolation { .. })),
            "{blocked:?}"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        drop(outside);
        assert_eq!(edit.save().unwrap(), SaveOutcome::Written);
        assert_eq!(edit.save().unwrap(), SaveOutcome::Unchanged);
    }
}
