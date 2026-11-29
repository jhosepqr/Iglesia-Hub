//! Qué archivo de `Shows/` o `Bibles/` entra al índice.
//!
//! El criterio está en la documentación del crate. Acá se aplica.

use crate::error::StoreError;
use crate::paths::{self, file_stem};
use camino::{Utf8Path, Utf8PathBuf};
use std::collections::BTreeMap;
use std::path::PathBuf;
use unicode_normalization::UnicodeNormalization;

pub(crate) struct Candidate {
    pub file_name: String,
    pub path: Utf8PathBuf,
}

enum DirState {
    Missing,
    Directory,
}

fn directory_state(path: &Utf8Path) -> Result<DirState, StoreError> {
    match paths::metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(DirState::Directory),
        Ok(_) => Err(StoreError::NotADirectory {
            path: path.to_path_buf(),
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(DirState::Missing),
        Err(error) if error.kind() == std::io::ErrorKind::NotADirectory => {
            Err(StoreError::NotADirectory {
                path: path.to_path_buf(),
            })
        }
        Err(source) => Err(StoreError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Lista los candidatos de `dir`. Si la carpeta no existe, el vec va vacío:
/// no se crea. Un nombre que no es UTF-8 se anota y no se descarta en silencio
/// con `to_string_lossy`.
pub(crate) fn list_extension(
    dir: &Utf8Path,
    extension: &str,
    non_utf8: &mut Vec<PathBuf>,
) -> Result<Vec<Candidate>, StoreError> {
    match directory_state(dir)? {
        DirState::Missing => Ok(Vec::new()),
        DirState::Directory => read_candidates(dir, extension, non_utf8),
    }
}

/// Nombres que no son UTF-8 en una carpeta que sí existe. `Config/` no se
/// filtra por extensión; igual hay que ver el nombre.
pub(crate) fn note_non_utf8(dir: &Utf8Path, non_utf8: &mut Vec<PathBuf>) -> Result<(), StoreError> {
    match directory_state(dir)? {
        DirState::Missing => Ok(()),
        DirState::Directory => {
            for entry in read_entries(dir)? {
                let entry = entry.map_err(|source| StoreError::Io {
                    path: dir.to_path_buf(),
                    source,
                })?;
                let name = entry.file_name();
                if name.to_str().is_none() {
                    non_utf8.push(dir.as_std_path().join(name));
                }
            }
            Ok(())
        }
    }
}

fn read_entries(dir: &Utf8Path) -> Result<std::fs::ReadDir, StoreError> {
    paths::read_dir(dir).map_err(|source| StoreError::Io {
        path: dir.to_path_buf(),
        source,
    })
}

fn read_candidates(
    dir: &Utf8Path,
    extension: &str,
    non_utf8: &mut Vec<PathBuf>,
) -> Result<Vec<Candidate>, StoreError> {
    let mut out = Vec::new();
    for entry in read_entries(dir)? {
        let entry = entry.map_err(|source| StoreError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let os_name = entry.file_name();
        let Some(name) = os_name.to_str() else {
            non_utf8.push(dir.as_std_path().join(os_name));
            continue;
        };
        if !is_candidate(name, extension) {
            continue;
        }
        let path = dir.join(name);
        if keep_candidate(&path) {
            out.push(Candidate {
                file_name: name.to_owned(),
                path,
            });
        }
    }
    out.sort_by(|left, right| left.file_name.cmp(&right.file_name));
    Ok(out)
}

/// Un directorio se saltea: `readFile` en `files.ts` devuelve "" si `lstat`
/// dice que es un directorio, y el show no entra. Si no se puede hacer stat,
/// el archivo se queda y la lectura deja el error en el registro.
fn keep_candidate(path: &Utf8Path) -> bool {
    match paths::metadata(path) {
        Ok(meta) if meta.is_file() => true,
        Ok(_) => false,
        Err(_) => true,
    }
}

/// Shows: `name.toLowerCase().endsWith(".show")` en
/// `src/electron/utils/files.ts:1081`, `:1211` y `:1271` (`main`), y el
/// tallo (`slice(0, -5)`) no está vacío. Eso es el listado. Que se pueda
/// abrir es [`is_show_load_target`]: `loadShowsCache` (`files.ts:1229`) y
/// `loadShowsAsync` (`files.ts:1311`) reabren `<tallo>.show` en minúsculas.
///
/// Biblias: el mismo corte con `.fsb`, que es el sufijo que
/// `readBiblesFolder` (`responsesMain.ts:338-345`) le saca al nombre con
/// `/\.fsb$/i`. Un nombre sin ese sufijo no entra: es la divergencia
/// deliberada con esa función, que lista todo lo de `readFolder`.
/// `readFolder` es `readdir` y no saltea ocultos, así que `.oculto.show`
/// y `~$Canto.show` entran.
pub(crate) fn is_candidate(name: &str, extension: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty() && ext.eq_ignore_ascii_case(extension)
}

/// Nombre que abre `loadScripture`: `<tallo>.fsb` con la extensión literal
/// en minúsculas (`responsesMain.ts:313`).
#[must_use]
pub(crate) fn scripture_load_name(file_name: &str) -> Option<String> {
    exact_load_name(file_name, "fsb")
}

/// Nombre que reabren `loadShowsCache` y `loadShowsAsync`: `<tallo>.show`
/// con la extensión literal en minúsculas (`files.ts:1229` y `:1311`).
#[must_use]
pub(crate) fn show_load_name(file_name: &str) -> Option<String> {
    exact_load_name(file_name, "show")
}

fn exact_load_name(file_name: &str, extension: &str) -> Option<String> {
    file_stem(file_name).map(|stem| format!("{stem}.{extension}"))
}

/// Verdadero si abrir [`scripture_load_name`] en este sistema de archivos
/// es este archivo. `Libro.fsb` siempre. `Libro.FSB` solo donde el FS
/// no distingue mayúsculas.
pub(crate) fn is_scripture_load_target(candidate: &Candidate) -> bool {
    is_exact_load_target(candidate, "fsb")
}

/// Verdadero si abrir [`show_load_name`] en este sistema de archivos es
/// este archivo. `Canto.show` siempre. `Canto.SHOW` solo donde el FS no
/// distingue mayúsculas.
pub(crate) fn is_show_load_target(candidate: &Candidate) -> bool {
    is_exact_load_target(candidate, "show")
}

fn is_exact_load_target(candidate: &Candidate, extension: &str) -> bool {
    let Some(exact) = exact_load_name(&candidate.file_name, extension) else {
        return false;
    };
    if candidate.file_name == exact {
        return true;
    }
    let Some(parent) = candidate.path.parent() else {
        return false;
    };
    lowercase_open_is_this_file(candidate, &parent.join(exact))
}

#[cfg(unix)]
fn lowercase_open_is_this_file(candidate: &Candidate, load_path: &Utf8Path) -> bool {
    paths::same_file(&candidate.path, load_path)
}

/// NTFS no distingue mayúsculas. `file_index` no está en stable, y `readdir`
/// devuelve un solo nombre: si solo cambia el caso, `<tallo>.fsb` o
/// `<tallo>.show` es este archivo. Una carpeta con
/// `fsutil file setCaseSensitiveInfo` no entra en esta suposición (M27).
#[cfg(windows)]
fn lowercase_open_is_this_file(candidate: &Candidate, load_path: &Utf8Path) -> bool {
    load_path
        .file_name()
        .is_some_and(|name| candidate.file_name.eq_ignore_ascii_case(name))
}

/// Clave de nuestro aviso de colisión: NFC y después `to_lowercase`.
/// FreeShow no usa esta clave al cargar shows. No es el id y no se escribe.
#[must_use]
pub(crate) fn collision_key(file_name: &str) -> String {
    let nfc: String = file_name.nfc().collect();
    nfc.to_lowercase()
}

/// Grupos con más de un path. La clave es [`collision_key`] del nombre.
/// No corta la apertura: el llamador anota el [`ih_model::Diagnostic`].
pub(crate) fn colliding_paths<'a>(
    files: impl IntoIterator<Item = (&'a str, Utf8PathBuf)>,
) -> BTreeMap<String, Vec<Utf8PathBuf>> {
    let mut groups: BTreeMap<String, Vec<Utf8PathBuf>> = BTreeMap::new();
    for (name, path) in files {
        groups.entry(collision_key(name)).or_default().push(path);
    }
    groups.retain(|_, paths| paths.len() > 1);
    for paths in groups.values_mut() {
        paths.sort();
        paths.dedup();
    }
    groups
}

/// El tallo se usa como nombre cuando el JSON no trae uno.
#[must_use]
pub(crate) fn stem_of(file_name: &str) -> Option<String> {
    file_stem(file_name).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::{Candidate, colliding_paths, collision_key, is_candidate};
    use camino::Utf8Path;
    use unicode_normalization::UnicodeNormalization;

    #[test]
    fn el_filtro_es_el_de_load_shows() {
        assert!(is_candidate("Canto.show", "show"));
        assert!(is_candidate("Canto.SHOW", "show"));
        assert!(is_candidate("Ñandú.fsb", "fsb"));
        assert!(is_candidate("Libro.FSB", "fsb"));
        assert!(is_candidate("Libro.Fsb", "fsb"));
        assert!(!is_candidate("notas.txt", "fsb"));
        assert!(is_candidate("CON.show", "show"));
        assert!(is_candidate(".oculto.show", "show"));
        assert!(is_candidate("~$Canto.show", "show"));
        assert!(!is_candidate(".DS_Store", "show"));
        assert!(!is_candidate(".show", "show"));
        assert!(!is_candidate("notas.txt", "show"));
        assert!(!is_candidate("Thumbs.db", "show"));
        assert!(!is_candidate("Desktop.ini", "show"));
        assert!(!is_candidate("Canto.show.tmp-1", "show"));
        assert!(!is_candidate("Canto.tmp", "show"));
        assert!(!is_candidate("Canto.show.bak", "show"));
        assert!(!is_candidate("Canto.show~", "show"));
        assert!(!is_candidate("leeme.md", "fsb"));
    }

    #[test]
    fn la_clave_junta_mayusculas_y_nfd() {
        assert_eq!(collision_key("A.show"), collision_key("a.show"));
        assert_ne!(collision_key("A.show"), collision_key("B.show"));
        let nfd: String = "Canción".nfd().collect::<String>() + ".show";
        assert_ne!(nfd, "Canción.show");
        assert_eq!(collision_key("Canción.show"), collision_key(&nfd));
    }

    #[test]
    fn la_colision_junta_los_dos_paths() {
        let base = Utf8Path::new("Shows");
        let files = [
            Candidate {
                file_name: "A.show".to_owned(),
                path: base.join("A.show"),
            },
            Candidate {
                file_name: "a.show".to_owned(),
                path: base.join("a.show"),
            },
            Candidate {
                file_name: "B.show".to_owned(),
                path: base.join("B.show"),
            },
        ];
        let groups = colliding_paths(
            files
                .iter()
                .map(|file| (file.file_name.as_str(), file.path.clone())),
        );
        assert_eq!(groups.len(), 1);
        let paths = groups.values().next().expect("grupo");
        assert_eq!(paths.len(), 2);
        assert!(paths.iter().any(|path| path.as_str().ends_with("A.show")));
        assert!(paths.iter().any(|path| path.as_str().ends_with("a.show")));

        let nfd: String = "Canción".nfd().collect::<String>() + ".show";
        let files = [
            Candidate {
                file_name: "Canción.show".to_owned(),
                path: base.join("Canción.show"),
            },
            Candidate {
                file_name: nfd.clone(),
                path: base.join(&nfd),
            },
        ];
        let groups = colliding_paths(
            files
                .iter()
                .map(|file| (file.file_name.as_str(), file.path.clone())),
        );
        let paths = groups.values().next().expect("grupo nfd");
        assert_eq!(paths.len(), 2);
        assert!(
            paths
                .iter()
                .any(|path| path.as_str().ends_with("Canción.show"))
        );
        assert!(
            paths.iter().any(|path| path.as_str().ends_with(&nfd)),
            "{paths:?}"
        );
    }
}
