use super::{Console, Library, ProjectPanel};
use camino::Utf8PathBuf;
use gpui::{Context, PathPromptOptions};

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
                                    Library::open(&path)
                                        .map(Some)
                                        .map_err(|error| error.to_string())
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

    fn finish_folder(&mut self, result: Result<Option<Library>, String>, cx: &mut Context<Self>) {
        self.folder_pending = false;
        match result {
            Ok(Some(library)) => {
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
