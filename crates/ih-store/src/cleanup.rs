//! Limpieza al arrancar. FreeShow distingue los shows por el sufijo `.show`
//! en `files.ts:1211,1271`. El límite de 30 minutos está en ARCHITECTURE §12.

use crate::paths::path_for_os;
use camino::Utf8Path;
use std::fs::{self, OpenOptions};
use std::io;
use std::time::{Duration, SystemTime};

const MIN_AGE: Duration = Duration::from_secs(30 * 60);

/// Retira temporales antiguos de guardado y de backup. Las aperturas de solo
/// lectura conservan su comportamiento. Al iniciar el motor se llama una vez.
pub fn cleanup_stale_temps(root: &Utf8Path) -> io::Result<usize> {
    cleanup_at(root, SystemTime::now())
}

fn cleanup_at(root: &Utf8Path, now: SystemTime) -> io::Result<usize> {
    let mut removed = 0;
    let mut first_error = None;
    for directory in [
        root.to_owned(),
        root.join(crate::SHOWS_FOLDER),
        root.join(crate::CONFIG_FOLDER),
        root.join(crate::backup::BACKUPS_FOLDER),
    ] {
        if let Err(error) = cleanup_directory(&directory, now, &mut removed) {
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(removed), Err)
}

fn cleanup_directory(directory: &Utf8Path, now: SystemTime, removed: &mut usize) -> io::Result<()> {
    let directory = path_for_os(directory);
    match fs::symlink_metadata(&directory) {
        Ok(metadata) if metadata.is_dir() && !crate::save::is_reparse_point(&metadata) => {}
        Ok(_) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    }
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some((base, suffix)) = name.to_str().and_then(|name| name.rsplit_once(".tmp-")) else {
            continue;
        };
        if suffix.is_empty()
            || !(matches!(base, ".ih-save" | ".ih-backup")
                || [".show", ".json", ".zip"]
                    .iter()
                    .any(|ext| base.to_ascii_lowercase().ends_with(ext)))
        {
            continue;
        }
        if !entry.file_type()?.is_file() || !is_old(&entry.metadata()?, now) {
            continue;
        }
        let path = entry.path();
        let file = match OpenOptions::new().read(true).write(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if file.try_lock().is_err() || !is_old(&file.metadata()?, now) {
            continue;
        }
        match fs::remove_file(path) {
            Ok(()) => *removed += 1,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn is_old(metadata: &fs::Metadata, now: SystemTime) -> bool {
    metadata
        .modified()
        .ok()
        .and_then(|modified| now.duration_since(modified).ok())
        .is_some_and(|age| age > MIN_AGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_limpieza_respeta_temporales_recientes_activos_y_archivos_ajenos() {
        let directory = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(directory.path()).unwrap();
        let shows = root.join(crate::SHOWS_FOLDER);
        fs::create_dir(&shows).unwrap();
        let now = SystemTime::now();
        let old = now - Duration::from_secs(3600);
        for name in [
            "Canto.show.tmp-abandonado",
            ".ih-save.tmp-activo",
            "ajeno.txt.tmp-copia",
            "Canto.show",
        ] {
            let file = File::create(shows.join(name)).unwrap();
            file.set_modified(old).unwrap();
        }
        fs::write(shows.join(".ih-save.tmp-reciente"), b"").unwrap();
        let active = OpenOptions::new()
            .read(true)
            .write(true)
            .open(shows.join(".ih-save.tmp-activo"))
            .unwrap();
        active.lock().unwrap();

        assert_eq!(cleanup_at(root, now).unwrap(), 1);
        assert!(!shows.join("Canto.show.tmp-abandonado").exists());
        assert!(shows.join("ajeno.txt.tmp-copia").exists());
        assert!(shows.join("Canto.show").exists());
        assert!(shows.join(".ih-save.tmp-reciente").exists());
        assert!(shows.join(".ih-save.tmp-activo").exists());
        drop(active);
        assert_eq!(cleanup_at(root, now).unwrap(), 1);
    }

    use std::fs::File;
}
