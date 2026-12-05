use crate::{BibleError, Scripture};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BibleEntry {
    pub name: String,
    pub path: PathBuf,
}

/// Directorios de `getDataFolderPath("scriptures")` y del fallback histórico.
#[derive(Debug)]
pub struct BibleLibrary {
    current: PathBuf,
    legacy: PathBuf,
}

impl BibleLibrary {
    /// `data_root` es la raíz resuelta por la app (p. ej. Documents/FreeShow).
    /// `documents` es el directorio Documents del usuario.
    pub fn new(data_root: &Path, documents: &Path) -> Self {
        Self {
            current: data_root.join("Bibles"),
            legacy: documents.join("Bibles"),
        }
    }

    /// Enumera solo la carpeta actual, como readBiblesFolder. Una carpeta
    /// inexistente equivale a un catálogo vacío.
    pub fn list(&self) -> Result<Vec<BibleEntry>, BibleError> {
        list_folder(&self.current)
    }

    /// Recibe el nombre del catálogo, con su capitalización y sin extensión.
    /// Si falla la lectura actual, prueba también Documents/Bibles.
    /// `expected_id` reemplaza el ID del archivo en memoria.
    pub fn open(&self, name: &str, expected_id: Option<&str>) -> Result<Scripture, BibleError> {
        let path = Path::new(name);
        if name.contains(['/', '\\'])
            || !matches!(path.components().next(), Some(Component::Normal(_)))
        {
            return Err(BibleError::InvalidName(name.to_owned()));
        }

        match open_named(&self.current, name, expected_id) {
            Ok(bible) => Ok(bible),
            Err(primary) if self.current != self.legacy => {
                match open_named(&self.legacy, name, expected_id) {
                    Err(BibleError::NotFound(_)) => Err(primary),
                    result => result,
                }
            }
            Err(error) => Err(error),
        }
    }
}

/// Abre un archivo y aplica, si corresponde, la identidad solicitada.
pub fn open_file(path: &Path, expected_id: Option<&str>) -> Result<Scripture, BibleError> {
    let metadata = fs::metadata(path).map_err(|error| io_error(path, error))?;
    if !metadata.is_file() {
        return Err(io_error(path, io::Error::other("no es un archivo regular")));
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err(BibleError::TooLarge(path.to_owned()));
    }
    let file = File::open(path).map_err(|error| io_error(path, error))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| io_error(path, error))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(BibleError::TooLarge(path.to_owned()));
    }
    Scripture::read(
        &bytes,
        expected_id,
        path.file_stem().and_then(|stem| stem.to_str()),
    )
}

fn open_named(
    folder: &Path,
    name: &str,
    expected_id: Option<&str>,
) -> Result<Scripture, BibleError> {
    // FreeShow abre primero el nombre .fsb literal. El listado también
    // muestra variantes de la capitalización de la extensión.
    let exact = folder.join(format!("{name}.fsb"));
    match fs::metadata(&exact) {
        Ok(_) => return open_file(&exact, expected_id),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(io_error(&exact, error)),
    }
    let entry = list_folder(folder)?
        .into_iter()
        .find(|entry| entry.name == name)
        .ok_or_else(|| BibleError::NotFound(name.to_owned()))?;
    open_file(&entry.path, expected_id)
}

fn list_folder(folder: &Path) -> Result<Vec<BibleEntry>, BibleError> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error(folder, error)),
    };
    let mut bibles = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| io_error(folder, error))?;
        let path = entry.path();
        if !path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("fsb"))
            || !entry
                .file_type()
                .map_err(|error| io_error(&path, error))?
                .is_file()
        {
            continue;
        }
        if let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) {
            bibles.push(BibleEntry {
                name: name.to_owned(),
                path,
            });
        }
    }
    bibles.sort_by(|left, right| left.name.cmp(&right.name).then(left.path.cmp(&right.path)));
    Ok(bibles)
}

fn io_error(path: &Path, source: io::Error) -> BibleError {
    BibleError::Io {
        path: path.to_owned(),
        source,
    }
}
