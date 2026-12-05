//! Copias locales de FreeShow. Entradas y nombre: `backup.ts:12-55,59-62,77-87`,
//! `store.ts:30-43` y `files.ts:358,428-434`. ZIP: `zip.ts:13-63`.

use crate::paths::{path_for_os, read_shared};
use camino::{Utf8Path, Utf8PathBuf};
use jiff::{ZonedDateTime, tz::TimeZone};
use std::fs;
use std::io;
use std::path::Path;
use zip::write::SimpleFileOptions;

pub(crate) const BACKUPS_FOLDER: &str = "Backups";

const STORES: &[(&str, &str)] = &[
    ("SYNCED_SETTINGS.json", "settings_synced.json"),
    ("THEMES.json", "themes.json"),
    ("PROJECTS.json", "projects.json"),
    ("STAGE.json", "stage.json"),
    ("OVERLAYS.json", "overlays.json"),
    ("TEMPLATES.json", "templates.json"),
    ("EVENTS.json", "events.json"),
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum BackupKind {
    Manual,
    Automatic,
}

#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    #[error("error de E/S al crear el backup: {0}")]
    Io(#[from] io::Error),
    #[error("error al escribir el ZIP: {0}")]
    Zip(#[from] zip::result::ZipError),
}

#[derive(Debug)]
pub struct BackupReport {
    pub path: Utf8PathBuf,
    pub skipped: Vec<SkippedBackupEntry>,
}

#[derive(Debug)]
pub struct SkippedBackupEntry {
    pub name: String,
    pub reason: String,
}

/// Crea un ZIP local. `user_data` ubica el `settings.json` de Electron.
/// Si no se indica, se busca en la raíz de datos.
pub fn create_backup(
    root: &Utf8Path,
    user_data: Option<&Utf8Path>,
    kind: BackupKind,
) -> Result<BackupReport, BackupError> {
    create_backup_at(root, user_data, kind, &ZonedDateTime::now())
}

/// Variante con reloj explícito para reproducir el nombre de FreeShow.
pub fn create_backup_at(
    root: &Utf8Path,
    user_data: Option<&Utf8Path>,
    kind: BackupKind,
    time: &ZonedDateTime,
) -> Result<BackupReport, BackupError> {
    let suffix = if kind == BackupKind::Automatic {
        "_auto"
    } else {
        ""
    };
    let filename = format!(
        "{}_{}{}.zip",
        time.timestamp()
            .to_zoned_datetime(TimeZone::UTC)
            .strftime("%Y-%m-%d"),
        time.strftime("%H-%M"),
        suffix
    );
    let directory = root.join(BACKUPS_FOLDER);
    let dir = path_for_os(&directory);
    fs::create_dir_all(&dir)?;

    let mut temp = tempfile::Builder::new()
        .prefix(".ih-backup.tmp-")
        .tempfile_in(&dir)?;
    temp.as_file().lock()?;
    let mut archive = zip::ZipWriter::new(temp.as_file_mut());
    let mut skipped = Vec::new();
    let config = root.join(crate::CONFIG_FOLDER);
    for (name, file) in STORES {
        let path = config.join(file);
        if path_for_os(&path).try_exists().unwrap_or(true) {
            add_file(&mut archive, name, &path, &mut skipped)?;
        }
    }
    add_file(
        &mut archive,
        "SETTINGS.json",
        &user_data.unwrap_or(root).join("settings.json"),
        &mut skipped,
    )?;

    let shows = root.join(crate::SHOWS_FOLDER);
    for name in show_names(&path_for_os(&shows), &mut skipped)? {
        add_file(
            &mut archive,
            &format!("SHOWS/{name}"),
            &shows.join(name),
            &mut skipped,
        )?;
    }
    archive.finish()?;
    temp.as_file().sync_all()?;
    let destination = directory.join(filename);
    temp.persist(path_for_os(&destination))
        .map_err(|error| error.error)?;
    Ok(BackupReport {
        path: destination,
        skipped,
    })
}

fn show_names(
    directory: &Path,
    skipped: &mut Vec<SkippedBackupEntry>,
) -> Result<Vec<String>, BackupError> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        if !name
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(".show")
        {
            continue;
        }
        match name.into_string() {
            Ok(name) if !name.contains(['\\', ':']) && !name.chars().any(char::is_control) => {
                names.push(name)
            }
            invalid => {
                let invalid = invalid.unwrap_or_else(|name| name.to_string_lossy().into_owned());
                skipped.push(SkippedBackupEntry {
                    name: format!("SHOWS/{invalid}"),
                    reason: "nombre de entrada inválido".into(),
                });
            }
        }
    }
    names.sort_unstable();
    Ok(names)
}

fn add_file(
    archive: &mut zip::ZipWriter<&mut fs::File>,
    entry: &str,
    source: &Utf8Path,
    skipped: &mut Vec<SkippedBackupEntry>,
) -> Result<(), BackupError> {
    // zip.ts:41-48: una entrada de origen defectuosa no invalida las demás.
    // Leemos antes de abrir la entrada del ZIP para que un error a mitad de
    // lectura tampoco deje un miembro incompleto en el archivo.
    let content = match fs::metadata(path_for_os(source)) {
        Ok(metadata) if metadata.is_file() => {
            read_shared(source).map_err(|error| format!("{error:?}"))
        }
        Ok(_) => Err("el origen no es un archivo regular".into()),
        Err(error) => Err(error.to_string()),
    };
    match content {
        Ok(bytes) => {
            use std::io::Write;
            archive.start_file(
                entry,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
            )?;
            archive.write_all(&bytes)?;
        }
        Err(reason) => skipped.push(SkippedBackupEntry {
            name: entry.to_owned(),
            reason,
        }),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copia_los_shows_validos_aunque_haya_origenes_rotos_o_nombres_invalidos() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        fs::create_dir(root.join("Shows")).unwrap();
        fs::create_dir(root.join("Shows/Roto.show")).unwrap();
        fs::write(root.join("Shows/Sano.show"), br#"["id",{}]"#).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("Shows/Ausente"), root.join("Shows/Enlace.show"))
                .unwrap();
            fs::write(root.join("Shows/invalido\\camino.show"), b"datos").unwrap();
        }
        let report = create_backup(root, None, BackupKind::Manual).unwrap();
        let skipped: Vec<_> = report
            .skipped
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert!(skipped.contains(&"SHOWS/Roto.show"));
        assert!(skipped.contains(&"SETTINGS.json"));
        #[cfg(unix)]
        {
            assert!(skipped.contains(&"SHOWS/Enlace.show"));
            assert!(skipped.contains(&"SHOWS/invalido\\camino.show"));
        }
        let mut zip = zip::ZipArchive::new(fs::File::open(report.path).unwrap()).unwrap();
        assert_eq!(zip.len(), 1);
        let mut bytes = Vec::new();
        zip.by_name("SHOWS/Sano.show")
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes, br#"["id",{}]"#);
    }

    use std::io::Read;
}
