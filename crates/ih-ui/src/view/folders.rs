use super::{Console, Library, ProjectPanel};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use camino::{Utf8Path, Utf8PathBuf};
use gpui::{Context, PathPromptOptions};

fn preference_file() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("IglesiaHub").join("last-folder"))
}

pub(super) fn remembered_folder() -> Option<Utf8PathBuf> {
    read_folder_preference(&preference_file()?)
}

fn read_folder_preference(file: &Path) -> Option<Utf8PathBuf> {
    let mut path = String::new();
    let mut file = File::open(file).ok()?.take(128 * 1024 + 1);
    if file.read_to_string(&mut path).ok()? > 128 * 1024 || path.is_empty() {
        return None;
    }
    let path = Utf8PathBuf::from(path);
    path.is_absolute().then_some(path)
}

fn save_folder_preference(file: &Path, folder: &Utf8Path) -> io::Result<()> {
    let parent = file.parent().expect("preference file in a directory");
    fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(folder.as_str().as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary.persist(file).map_err(|error| error.error)?;
    Ok(())
}

impl Console {
    pub(super) fn choose_folder(&mut self, cx: &mut Context<Self>) {
        if self.folder_pending || self.import_pending {
            return;
        }
        if self.projects.is_pending() {
            self.folder_error = Some("Espera a que termine la carga del proyecto.".to_owned());
            self.wake_stage(cx);
            cx.notify();
            return;
        }
        if self
            .editor
            .is_some_and(|window| window.update(cx, |_, _, _| ()).is_ok())
            || self
                .scripture
                .is_some_and(|window| window.update(cx, |_, _, _| ()).is_ok())
        {
            self.folder_error = Some(
                "Cierra el editor y la consulta bíblica antes de cambiar de carpeta.".to_owned(),
            );
            self.wake_stage(cx);
            cx.notify();
            return;
        }

        self.folder_pending = true;
        self.folder_error = None;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Selecciona la carpeta de datos de FreeShow".into()),
        });
        self.wake_stage(cx);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = match selection.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(path) => match Utf8PathBuf::from_path_buf(path) {
                        Ok(path) => {
                            cx.background_executor()
                                .spawn(async move {
                                    let library = Library::open(&path)
                                        .map_err(|error| error.to_string())?;
                                    let saved = preference_file()
                                        .ok_or_else(|| io::Error::other("carpeta de configuración indisponible"))
                                        .and_then(|file| {
                                            let folder = library.data_path().unwrap_or(&path);
                                            save_folder_preference(&file, folder)
                                        })
                                        .err()
                                        .map(|error| format!("Se abrió la carpeta. No se pudo guardar la preferencia: {error}"));
                                    Ok(Some((library, saved)))
                                })
                                .await
                        }
                        Err(_) => Err("La ruta de la carpeta no está en UTF-8.".to_owned()),
                    },
                    None => Ok(None),
                },
                Ok(Ok(None)) => Ok(None),
                Ok(Err(error)) => Err(error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update(cx, |console, cx| console.finish_folder(result, cx));
        })
        .detach();
    }

    fn finish_folder(
        &mut self,
        result: Result<Option<(Library, Option<String>)>, String>,
        cx: &mut Context<Self>,
    ) {
        self.folder_pending = false;
        match result {
            Ok(Some((library, warning))) => {
                self.folder_error = warning;
                self.folder_epoch += 1;
                self.search_epoch += 1;
                self.search_index = None;
                self.search_result = None;
                self.search_text.clear();
                self.projects = ProjectPanel::new(library.project_choices());
                self.editor_error = None;
                self.import_status = None;
                self.state.clear_preview();
                let folder = library.folder_label();
                self.library = library;
                self.header.update(cx, |header, cx| {
                    header.folder = folder;
                    cx.notify();
                });
            }
            Ok(None) => {}
            Err(error) => self.folder_error = Some(format!("No se pudo abrir la carpeta: {error}")),
        }
        self.wake_stage(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recuerda_la_ultima_carpeta_abierta() {
        let temp = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(temp.path()).unwrap();
        let file = root.join("config/last-folder");
        let first = root.join("Culto mañana");
        let second = root.join("Otra carpeta");
        assert!(read_folder_preference(file.as_std_path()).is_none());
        save_folder_preference(file.as_std_path(), &first).unwrap();
        assert_eq!(read_folder_preference(file.as_std_path()), Some(first));
        save_folder_preference(file.as_std_path(), &second).unwrap();
        assert_eq!(read_folder_preference(file.as_std_path()), Some(second));
    }
}
