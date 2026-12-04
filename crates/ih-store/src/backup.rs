//! Copias locales de FreeShow. Entradas y nombre: `backup.ts:12-55,59-62,77-87`,
//! `store.ts:30-43` y `files.ts:358,428-434`. ZIP: `zip.ts:13-63`.

use crate::paths::{open_shared, path_for_os};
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
    #[error("nombre de archivo no válido para el ZIP: {0}")]
    InvalidEntry(String),
}

/// Crea un ZIP local. `user_data` ubica el `settings.json` de Electron.
/// Si no se indica, se busca en la raíz de datos.
pub fn create_backup(
    root: &Utf8Path,
    user_data: Option<&Utf8Path>,
    kind: BackupKind,
) -> Result<Utf8PathBuf, BackupError> {
    create_backup_at(root, user_data, kind, &ZonedDateTime::now())
}

/// Variante con reloj explícito para reproducir el nombre de FreeShow.
pub fn create_backup_at(
    root: &Utf8Path,
    user_data: Option<&Utf8Path>,
    kind: BackupKind,
    time: &ZonedDateTime,
) -> Result<Utf8PathBuf, BackupError> {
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
    let config = root.join(crate::CONFIG_FOLDER);
    for (name, file) in STORES {
        add_file(&mut archive, name, &config.join(file))?;
    }
    add_file(
        &mut archive,
        "SETTINGS.json",
        &user_data.unwrap_or(root).join("settings.json"),
    )?;

    let shows = root.join(crate::SHOWS_FOLDER);
    for name in show_names(&path_for_os(&shows))? {
        add_file(&mut archive, &format!("SHOWS/{name}"), &shows.join(name))?;
    }
    archive.finish()?;
    temp.as_file().sync_all()?;
    let destination = directory.join(filename);
    temp.persist(path_for_os(&destination))
        .map_err(|error| error.error)?;
    Ok(destination)
}

fn show_names(directory: &Path) -> Result<Vec<String>, BackupError> {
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
        let name = name
            .into_string()
            .map_err(|name| BackupError::InvalidEntry(name.to_string_lossy().into_owned()))?;
        if name.contains('\\') {
            return Err(BackupError::InvalidEntry(name));
        }
        names.push(name);
    }
    names.sort_unstable();
    Ok(names)
}

fn add_file(
    archive: &mut zip::ZipWriter<&mut fs::File>,
    entry: &str,
    source: &Utf8Path,
) -> Result<(), BackupError> {
    let metadata = match fs::metadata(path_for_os(source)) {
        Ok(metadata) if metadata.is_file() => metadata,
        Ok(_) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let mut file = open_shared(source)?;
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(metadata.len() >= u64::from(u32::MAX));
    archive.start_file(entry, options)?;
    io::copy(&mut file, archive)?;
    Ok(())
}
