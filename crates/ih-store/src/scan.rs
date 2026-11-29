//! Qué archivo de `Shows/` o `Bibles/` entra al índice.
//!
//! El criterio está en la documentación del crate. Acá se aplica.

use crate::error::{EntryKind, StoreError};
use crate::paths::{self, file_stem, is_hidden};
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

/// Un directorio se saltea. Si no se puede hacer stat, se queda: la lectura
/// va a dejar el error en el registro.
fn keep_candidate(path: &Utf8Path) -> bool {
    match paths::metadata(path) {
        Ok(meta) if is_hidden(&meta) => false,
        Ok(meta) if meta.is_file() => true,
        Ok(_) => false,
        Err(_) => true,
    }
}

pub(crate) fn is_candidate(name: &str, extension: &str) -> bool {
    if ignored_name(name) {
        return false;
    }
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty() && ext.eq_ignore_ascii_case(extension)
}

fn ignored_name(name: &str) -> bool {
    if name.starts_with('.') || name.starts_with("~$") || name.ends_with('~') {
        return true;
    }
    let lower = name.to_lowercase();
    if matches!(
        lower.as_str(),
        "thumbs.db" | "ehthumbs.db" | "desktop.ini" | "ds_store"
    ) {
        return true;
    }
    if lower.contains(".tmp-") {
        return true;
    }
    let extension = lower.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
    matches!(
        extension,
        "tmp" | "temp" | "bak" | "swp" | "swo" | "partial" | "orig"
    )
}

/// Clave de colisión: NFC y después `to_lowercase`. No es el id y no se escribe.
#[must_use]
pub(crate) fn collision_key(file_name: &str) -> String {
    let nfc: String = file_name.nfc().collect();
    nfc.to_lowercase()
}

pub(crate) fn ensure_unique(files: &[Candidate], kind: EntryKind) -> Result<(), StoreError> {
    let mut groups: BTreeMap<String, Vec<Utf8PathBuf>> = BTreeMap::new();
    for file in files {
        groups
            .entry(collision_key(&file.file_name))
            .or_default()
            .push(file.path.clone());
    }
    let mut paths = Vec::new();
    for group in groups.values() {
        if group.len() > 1 {
            paths.extend(group.iter().cloned());
        }
    }
    if paths.is_empty() {
        Ok(())
    } else {
        paths.sort();
        paths.dedup();
        Err(StoreError::NameCollision { kind, paths })
    }
}

/// El tallo se usa como nombre cuando el JSON no trae uno.
#[must_use]
pub(crate) fn stem_of(file_name: &str) -> Option<String> {
    file_stem(file_name).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::{Candidate, collision_key, ensure_unique, is_candidate};
    use crate::error::{EntryKind, StoreError};
    use camino::Utf8Path;
    use unicode_normalization::UnicodeNormalization;

    #[test]
    fn el_filtro_deja_shows_y_saltea_basura() {
        assert!(is_candidate("Canto.show", "show"));
        assert!(is_candidate("Canto.SHOW", "show"));
        assert!(is_candidate("Ñandú.fsb", "fsb"));
        assert!(is_candidate("CON.show", "show"));
        assert!(!is_candidate(".oculto.show", "show"));
        assert!(!is_candidate(".DS_Store", "show"));
        assert!(!is_candidate(".show", "show"));
        assert!(!is_candidate("notas.txt", "show"));
        assert!(!is_candidate("Thumbs.db", "show"));
        assert!(!is_candidate("Desktop.ini", "show"));
        assert!(!is_candidate("Canto.show.tmp-1", "show"));
        assert!(!is_candidate("Canto.tmp", "show"));
        assert!(!is_candidate("Canto.show.bak", "show"));
        assert!(!is_candidate("Canto.show~", "show"));
        assert!(!is_candidate("~$Canto.show", "show"));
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
    fn ensure_unique_devuelve_los_dos_paths() {
        let base = Utf8Path::new("Shows");
        let files = vec![
            Candidate {
                file_name: "A.show".to_owned(),
                path: base.join("A.show"),
            },
            Candidate {
                file_name: "a.show".to_owned(),
                path: base.join("a.show"),
            },
        ];
        let error = ensure_unique(&files, EntryKind::Show).expect_err("colisión");
        match error {
            StoreError::NameCollision { kind, paths } => {
                assert_eq!(kind, EntryKind::Show);
                assert_eq!(paths.len(), 2);
                assert!(paths.iter().any(|path| path.as_str().ends_with("A.show")));
                assert!(paths.iter().any(|path| path.as_str().ends_with("a.show")));
            }
            other => panic!("se esperaba NameCollision, llegó {other}"),
        }

        let nfd: String = "Canción".nfd().collect::<String>() + ".show";
        let files = vec![
            Candidate {
                file_name: "Canción.show".to_owned(),
                path: base.join("Canción.show"),
            },
            Candidate {
                file_name: nfd.clone(),
                path: base.join(&nfd),
            },
        ];
        let error = ensure_unique(&files, EntryKind::Show).expect_err("nfd");
        let StoreError::NameCollision { paths, .. } = error else {
            panic!("se esperaba NameCollision, llegó {error}");
        };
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
