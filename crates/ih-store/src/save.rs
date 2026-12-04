//! Escritura de archivos existentes de FreeShow (ChurchApps, GPL-3.0).
//!
//! Origen: `save.ts:46,83` (`storeData`, `saveShow`), `store.ts:30,188`
//! (`storeFilesData`, `safeStoreSet`) y `utils/files.ts:166` (`writeFile`).
//! `backup.ts:12` coordina backups después del guardado y queda en su flujo propio.

use crate::paths::{path_for_os, read_shared};
use crate::{CONFIG_FOLDER, DataRoot, FileFailure, MAX_DOCUMENT_BYTES, ShowId, StoreError};
use camino::{Utf8Path, Utf8PathBuf};
use ih_model::{
    ParseError, ProjectFile, Settings, ShowFile, SyncedSettings, parse_projects, parse_settings,
    parse_show, parse_synced_settings, write_projects, write_settings, write_show,
    write_synced_settings,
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
    #[error("se reemplazó {path}, pero no se pudieron leer sus metadatos: {source}")]
    AfterReplace {
        path: Utf8PathBuf,
        source: io::Error,
    },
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
pub struct DocumentEdit<T> {
    path: Utf8PathBuf,
    baseline: Baseline,
    parse: fn(&[u8]) -> Result<T, ParseError>,
    serialize: fn(&T) -> Result<Vec<u8>, ParseError>,
    validate_edit: Option<ValidateEdit<T>>,
    pub value: T,
}

impl DataRoot {
    pub fn edit_show(&self, id: &ShowId) -> Result<DocumentEdit<ShowFile>, SaveError> {
        let record = self.read_show(id).map_err(Box::new)?;
        let mut edit = DocumentEdit::open(&record.path, parse_show, write_show)?;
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
        )
    }

    pub fn edit_synced_settings(&self) -> Result<DocumentEdit<SyncedSettings>, SaveError> {
        let path = self.path().join(CONFIG_FOLDER).join("settings_synced.json");
        DocumentEdit::open(
            &path,
            |bytes| Ok(parse_synced_settings(bytes)?.value),
            write_synced_settings,
        )
    }

    /// Ajustes locales cuando la raíz abierta es también la carpeta de usuario.
    pub fn edit_settings(&self) -> Result<DocumentEdit<Settings>, SaveError> {
        let path = self.path().join("settings.json");
        DocumentEdit::open(
            &path,
            |bytes| Ok(parse_settings(bytes)?.value),
            write_settings,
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
        let bytes = (self.serialize)(&self.value)?;
        if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err(SaveError::TooLarge);
        }
        if bytes == self.baseline.bytes {
            self.baseline.verify(&self.path)?;
            return Ok(SaveOutcome::Unchanged);
        }

        let path = path_for_os(&self.path);
        let parent = path
            .parent()
            .ok_or_else(|| SaveError::NotRegular(self.path.clone()))?;
        let _lock = lock_document(&self.path, parent)?;
        self.baseline.verify(&self.path)?;
        let permissions = regular_metadata(&self.path, &path)?.permissions();
        let mut temp = tempfile::Builder::new()
            .prefix(".ih-save.tmp-")
            .tempfile_in(parent)
            .map_err(|error| io_error(&self.path, error))?;
        temp.write_all(&bytes)
            .map_err(|error| io_error(&self.path, error))?;
        temp.as_file()
            .set_permissions(permissions)
            .map_err(|error| io_error(&self.path, error))?;
        temp.as_file()
            .sync_all()
            .map_err(|error| io_error(&self.path, error))?;
        before_replace().map_err(|error| io_error(&self.path, error))?;

        let mut backoff = [20, 40, 80, 160, 320, 500, 500].into_iter();
        loop {
            self.baseline.verify(&self.path)?;
            match temp.persist(&path) {
                Ok(file) => {
                    // Windows puede actualizar la fecha al cerrar el último handle de escritura.
                    drop(file);
                    self.baseline.bytes = bytes;
                    self.baseline.modified = fs::metadata(&path)
                        .and_then(|metadata| metadata.modified())
                        .map_err(|source| SaveError::AfterReplace {
                            path: self.path.clone(),
                            source,
                        })?;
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
}

#[derive(PartialEq)]
struct Baseline {
    bytes: Vec<u8>,
    modified: SystemTime,
}

impl Baseline {
    fn read(path: &Utf8Path) -> Result<Self, SaveError> {
        let os = path_for_os(path);
        let last_modified = || {
            regular_metadata(path, &os)?
                .modified()
                .map_err(|error| io_error(path, error))
        };
        let modified = last_modified()?;
        let bytes = read_shared(path).map_err(|failure| SaveError::Read {
            path: path.to_owned(),
            failure,
        })?;
        if last_modified()? != modified {
            return Err(SaveError::Conflict(path.to_owned()));
        }
        Ok(Self { bytes, modified })
    }

    fn verify(&self, path: &Utf8Path) -> Result<(), SaveError> {
        match Self::read(path) {
            Ok(current) if *self == current => Ok(()),
            Ok(_) => Err(SaveError::Conflict(path.to_owned())),
            Err(SaveError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
                Err(SaveError::Conflict(path.to_owned()))
            }
            Err(error) => Err(error),
        }
    }
}

fn regular_metadata(path: &Utf8Path, os: &Path) -> Result<Metadata, SaveError> {
    let metadata = fs::symlink_metadata(os).map_err(|error| io_error(path, error))?;
    if !metadata.is_file() || is_reparse_point(&metadata) {
        return Err(SaveError::NotRegular(path.to_owned()));
    }
    Ok(metadata)
}

#[cfg(windows)]
fn is_reparse_point(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_: &Metadata) -> bool {
    false
}

fn lock_document(path: &Utf8Path, parent: &Path) -> Result<File, SaveError> {
    // El hash evita exceder el máximo de nombre al añadir un sufijo al show.
    let name = path
        .file_name()
        .ok_or_else(|| SaveError::NotRegular(path.to_owned()))?;
    let digest = Sha256::digest(name.as_bytes());
    let key = u128::from_be_bytes(digest[..16].try_into().expect("SHA-256 tiene 32 bytes"));
    let lock_path = parent.join(format!(".ih-save-{key:032x}.lock"));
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
    // Conservar el archivo permite que todos los escritores esperen en el mismo inode.
    Ok(lock)
}

fn is_sharing_violation(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33 | 1176 | 1177))
}

fn should_retry(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::PermissionDenied || is_sharing_violation(error)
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
