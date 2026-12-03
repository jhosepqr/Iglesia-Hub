//! Paths de la API y paths de la llamada al OS.
//!
//! La API habla `Utf8Path`. En Windows, la llamada al OS usa el prefijo
//! `\\?\` (y `\\?\UNC\…` si es UNC) para pasar de 260 caracteres sin depender
//! de `LongPathsEnabled`. `dunce::simplified` se lo saca al path que se
//! guarda o se compara. El prefijo no vuelve al JSON.
//!
//! `~` no es el home. Un path que lo trae se respeta.

use crate::error::StoreError;
use camino::{Utf8Path, Utf8PathBuf};
use std::fs::OpenOptions;
use std::io::Read;
use std::path::PathBuf;

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;

/// `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`.
///
/// El default de `OpenOptions` ya los trae. Se fijan igual, para que un
/// helper que arme las opciones de cero no los pierda. Sin
/// `FILE_SHARE_DELETE`, un replace de afuera falla por uso compartido.
#[cfg(windows)]
const FILE_SHARE_READ: u32 = 0x0000_0001;
#[cfg(windows)]
const FILE_SHARE_WRITE: u32 = 0x0000_0002;
#[cfg(windows)]
const FILE_SHARE_DELETE: u32 = 0x0000_0004;

/// Path absoluto, sin prefijo `\\?\`, en UTF-8.
pub(crate) fn absolute_utf8(path: &Utf8Path) -> Result<Utf8PathBuf, StoreError> {
    let absolute = if path.as_std_path().is_absolute() {
        path.as_std_path().to_path_buf()
    } else {
        let cwd = std::env::current_dir().map_err(|source| StoreError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        cwd.join(path.as_std_path())
    };
    let simplified = dunce::simplified(&absolute);
    utf8_buf(simplified.to_path_buf())
}

pub(crate) fn utf8_buf(path: PathBuf) -> Result<Utf8PathBuf, StoreError> {
    Utf8PathBuf::from_path_buf(path).map_err(|path| StoreError::PathNotUtf8 { path })
}

/// Path que se le pasa a `File::open` / `read_dir`. En Windows es extendido.
pub(crate) fn path_for_os(path: &Utf8Path) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(extended) = windows_extended_path(path.as_str()) {
            return PathBuf::from(extended);
        }
        if let Ok(cwd) = std::env::current_dir() {
            let joined = cwd.join(path.as_std_path());
            if let Some(text) = joined.to_str()
                && let Some(extended) = windows_extended_path(text)
            {
                return PathBuf::from(extended);
            }
        }
        path.as_std_path().to_path_buf()
    }
    #[cfg(not(windows))]
    {
        path.as_std_path().to_path_buf()
    }
}

/// Prefijo `\\?\` para un path absoluto de Windows.
///
/// Acepta `/` o `\`. `None` si no es drive absoluto (`C:\…`) ni UNC
/// (`\\servidor\recurso\…`). `C:relativo` no es absoluto. Un path que ya
/// trae `\\?\` se devuelve con barras invertidas, sin un segundo prefijo.
///
/// `.` y `..` se resuelven antes del prefijo: con `\\?\` Windows no los
/// normaliza. En un UNC, `..` no sube del recurso (los dos primeros
/// tramos se quedan).
#[cfg(any(windows, test))]
#[must_use]
pub(crate) fn windows_extended_path(path: &str) -> Option<String> {
    let slash = path.replace('/', "\\");
    if let Some(rest) = slash.strip_prefix(r"\\?\") {
        return Some(format!(r"\\?\{rest}"));
    }
    if let Some(rest) = slash.strip_prefix(r"\\") {
        return extended_unc(rest);
    }
    extended_drive(&slash)
}

#[cfg(any(windows, test))]
fn extended_drive(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || bytes[2] != b'\\' {
        return None;
    }
    let rest = path[3..].trim_start_matches('\\');
    let parts = collapse(rest.split('\\'), 0)?;
    let mut out = String::from(r"\\?\");
    out.push(char::from(bytes[0]));
    out.push(':');
    out.push('\\');
    out.push_str(&parts.join("\\"));
    Some(out)
}

#[cfg(any(windows, test))]
fn extended_unc(rest: &str) -> Option<String> {
    let parts = collapse(rest.split('\\'), 2)?;
    Some(format!(r"\\?\UNC\{}", parts.join("\\")))
}

/// `keep` son los tramos que `..` no puede sacar (0 en un drive, 2 en UNC).
#[cfg(any(windows, test))]
fn collapse<'a>(parts: impl Iterator<Item = &'a str>, keep: usize) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for part in parts {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if out.len() > keep {
                out.pop();
            }
            continue;
        }
        out.push(part.to_owned());
    }
    if out.len() < keep { None } else { Some(out) }
}

pub(crate) fn open_shared(path: &Utf8Path) -> std::io::Result<std::fs::File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    options.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE);
    options.open(path_for_os(path))
}

/// Tope de un `.show`, un `.fsb` o un JSON de `Config`. FreeShow no lo tiene.
pub const MAX_DOCUMENT_BYTES: u64 = 256 * 1024 * 1024;

/// Lee el archivo entero, con tope.
///
/// Primero mira `metadata().len()`. Si pasa el tope, no lee. Igual usa
/// `take(tope + 1)`: si el archivo crece entre el stat y la lectura, no se
/// carga más que el tope.
pub(crate) fn read_shared(path: &Utf8Path) -> Result<Vec<u8>, crate::FileFailure> {
    if let Ok(meta) = metadata(path) {
        let len = meta.len();
        if len > MAX_DOCUMENT_BYTES {
            return Err(crate::FileFailure::TooLarge {
                len,
                limit: MAX_DOCUMENT_BYTES,
            });
        }
    }
    let file = open_shared(path).map_err(|error| crate::FileFailure::io(&error))?;
    let mut bytes = Vec::new();
    std::io::Read::take(file, MAX_DOCUMENT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| crate::FileFailure::io(&error))?;
    if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
        let len = metadata(path)
            .map(|meta| meta.len())
            .unwrap_or(bytes.len() as u64);
        return Err(crate::FileFailure::TooLarge {
            len,
            limit: MAX_DOCUMENT_BYTES,
        });
    }
    Ok(bytes)
}

pub(crate) fn metadata(path: &Utf8Path) -> std::io::Result<std::fs::Metadata> {
    std::fs::metadata(path_for_os(path))
}

/// El mismo archivo, por dispositivo e inodo. En APFS insensible,
/// `Libro.fsb` y `Libro.FSB` coinciden. En ext4, no.
///
/// En Windows `file_index` es API de nightly (`windows_by_handle`). Ahí la
/// decisión está en [`crate::scan::is_scripture_load_target`]: el nombre
/// solo difiere en mayúsculas.
#[cfg(unix)]
pub(crate) fn same_file(left: &Utf8Path, right: &Utf8Path) -> bool {
    let Ok(left_meta) = metadata(left) else {
        return false;
    };
    let Ok(right_meta) = metadata(right) else {
        return false;
    };
    (left_meta.dev(), left_meta.ino()) == (right_meta.dev(), right_meta.ino())
}

pub(crate) fn read_dir(path: &Utf8Path) -> std::io::Result<std::fs::ReadDir> {
    std::fs::read_dir(path_for_os(path))
}

#[must_use]
pub(crate) fn file_stem(file_name: &str) -> Option<&str> {
    let (stem, _) = file_name.rsplit_once('.')?;
    if stem.is_empty() { None } else { Some(stem) }
}

#[cfg(test)]
mod tests {
    use super::windows_extended_path;

    #[test]
    fn drive_con_barras_y_unicode() {
        assert_eq!(
            windows_extended_path(r"C:\Iglesia\Shows\a.show").as_deref(),
            Some(r"\\?\C:\Iglesia\Shows\a.show")
        );
        assert_eq!(
            windows_extended_path("C:/Iglesia/niños/Canción.show").as_deref(),
            Some(r"\\?\C:\Iglesia\niños\Canción.show")
        );
    }

    #[test]
    fn unc_y_prefijo_ya_puesto() {
        assert_eq!(
            windows_extended_path(r"\\servidor\recurso\Shows\a.show").as_deref(),
            Some(r"\\?\UNC\servidor\recurso\Shows\a.show")
        );
        assert_eq!(
            windows_extended_path("//servidor/recurso/a.show").as_deref(),
            Some(r"\\?\UNC\servidor\recurso\a.show")
        );
        assert_eq!(
            windows_extended_path(r"\\?\C:\ya.show").as_deref(),
            Some(r"\\?\C:\ya.show")
        );
        assert_eq!(
            windows_extended_path(r"\\?\UNC\servidor\recurso\a.show").as_deref(),
            Some(r"\\?\UNC\servidor\recurso\a.show")
        );
    }

    #[test]
    fn puntos_y_lo_que_no_es_absoluto() {
        assert_eq!(
            windows_extended_path(r"C:\foo\.\bar\..\baz.show").as_deref(),
            Some(r"\\?\C:\foo\baz.show")
        );
        assert_eq!(
            windows_extended_path(r"\\servidor\recurso\..\otro\a.show").as_deref(),
            Some(r"\\?\UNC\servidor\recurso\otro\a.show")
        );
        assert_eq!(windows_extended_path(r"Shows\a.show"), None);
        assert_eq!(windows_extended_path(r"C:relativo\a.show"), None);
        assert_eq!(windows_extended_path(r"\\servidor"), None);
        assert_eq!(windows_extended_path(r"~\"), None);
    }

    #[test]
    fn un_path_largo_lleva_prefijo() {
        let larga = format!(r"C:\Iglesia\{}\Canto.show", "a".repeat(300));
        let extended = windows_extended_path(&larga).expect("drive absoluto");
        assert!(extended.starts_with(r"\\?\C:\"));
        assert!(extended.contains("Canto.show"));
        assert!(extended.chars().count() > 260);
    }
}
