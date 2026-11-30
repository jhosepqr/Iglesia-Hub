use crate::{DataRoot, FileFailure, MAX_DOCUMENT_BYTES, ShowId, StoreError, paths};
use camino::Utf8PathBuf;
use ih_model::{ParseError, ShowFile, parse_show, write_show};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error(transparent)]
    Store(#[from] Box<StoreError>),
    #[error("no se pudo leer {path}: {failure:?}")]
    Read {
        path: Utf8PathBuf,
        failure: FileFailure,
    },
    #[error(transparent)]
    Parse(#[from] ParseError),
    #[error("{0} cambió desde que se abrió")]
    Conflict(Utf8PathBuf),
    #[error("{0} no es un archivo regular")]
    NotRegular(Utf8PathBuf),
    #[error("el id del show debe seguir siendo {0}")]
    ChangedId(ShowId),
    #[error("el show supera el tamaño permitido de {MAX_DOCUMENT_BYTES} bytes")]
    TooLarge,
    #[error("no se pudo escribir {path}: {source}")]
    Io {
        path: Utf8PathBuf,
        source: io::Error,
    },
}

/// Sesión de escritura para un único archivo. Conserva el contenido original
/// para detectar modificaciones externas antes de reemplazarlo.
pub struct ShowDocument {
    path: Utf8PathBuf,
    id: ShowId,
    baseline: Vec<u8>,
    pub file: ShowFile,
}

impl ShowDocument {
    /// Solo abre archivos que el lector de FreeShow reconoce y cuyo JSON
    /// estricto se puede guardar sin recurrir a rescates de contenido truncado.
    pub fn open(root: &DataRoot, id: &ShowId) -> Result<Self, SaveError> {
        let path = root.read_show(id).map_err(Box::new)?.path.clone();
        let os_path = paths::path_for_os(&path);
        let metadata = fs::symlink_metadata(&os_path).map_err(|source| SaveError::Io {
            path: path.clone(),
            source,
        })?;
        if !metadata.is_file() {
            return Err(SaveError::NotRegular(path));
        }
        let baseline = read(&path)?;
        let file = parse_show(&baseline)?;
        if file.id != id.as_str() {
            return Err(SaveError::Conflict(path));
        }
        Ok(Self {
            path,
            id: id.clone(),
            baseline,
            file,
        })
    }

    /// Escribe un temporal en el mismo directorio y reemplaza el original.
    /// Las sesiones de Iglesia Hub se serializan con un archivo de bloqueo
    /// por show; las aplicaciones externas se comprueban antes del reemplazo.
    pub fn save(&mut self) -> Result<(), SaveError> {
        if self.file.id != self.id.as_str() {
            return Err(SaveError::ChangedId(self.id.clone()));
        }
        let bytes = write_show(&self.file)?;
        if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err(SaveError::TooLarge);
        }
        let io_error = |source| SaveError::Io {
            path: self.path.clone(),
            source,
        };
        let path = paths::path_for_os(&self.path);
        let lock_path = path.with_extension("show.ih-lock");
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(io_error)?;
        lock.lock().map_err(io_error)?;
        let parent = path
            .parent()
            .ok_or_else(|| SaveError::NotRegular(self.path.clone()))?;
        let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(io_error)?;
        let metadata = fs::symlink_metadata(&path).map_err(io_error)?;
        if !metadata.is_file() {
            return Err(SaveError::NotRegular(self.path.clone()));
        }
        temp.write_all(&bytes).map_err(io_error)?;
        temp.as_file()
            .set_permissions(metadata.permissions())
            .map_err(io_error)?;
        temp.as_file().sync_all().map_err(io_error)?;
        if read(&self.path)? != self.baseline {
            return Err(SaveError::Conflict(self.path.clone()));
        }
        temp.persist(&path).map_err(|error| io_error(error.error))?;
        self.baseline = bytes;
        Ok(())
    }
}

fn read(path: &camino::Utf8Path) -> Result<Vec<u8>, SaveError> {
    paths::read_shared(path).map_err(|failure| SaveError::Read {
        path: path.to_owned(),
        failure,
    })
}
