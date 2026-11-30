use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

use camino::Utf8Path;
use gpui::{Context, PathPromptOptions};
use ih_store::{DataRoot, SHOWS_FOLDER, open_root};

use super::Console;

impl Console {
    pub(super) fn import_song(&mut self, cx: &mut Context<Self>) {
        if self.folder_pending || self.import_pending {
            return;
        }
        let Some(root) = self.library.data_path().map(ToOwned::to_owned) else {
            return;
        };
        self.import_pending = true;
        self.import_status = Some("Seleccionando archivo…".to_owned());
        self.wake_stage(cx);
        cx.notify();
        let selected = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                "Selecciona una letra TXT, ChordPro, OpenLyrics XML o ProPresenter 4–6".into(),
            ),
        });
        cx.spawn(async move |this, cx| {
            let outcome = match selected.await {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        cx.background_executor()
                            .spawn(async move { import_file(&root, &path).map(Some) })
                            .await
                    } else {
                        Ok(None)
                    }
                }
                Ok(Ok(None)) => Ok(None),
                Ok(Err(error)) => Err(error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update(cx, |console, cx| {
                console.import_pending = false;
                console.import_status = match outcome {
                    Ok(Some((name, root))) => {
                        console.library.refresh_catalog(root);
                        console.search_epoch += 1;
                        console.search_index = None;
                        console.search_result = None;
                        Some(format!("Letra importada: {name}"))
                    }
                    Ok(None) => None,
                    Err(error) => Some(error),
                };
                console.wake_stage(cx);
                cx.notify();
            });
        })
        .detach();
    }
}

fn import_file(root: &Utf8Path, source: &Path) -> Result<(String, DataRoot), String> {
    const MAX_BYTES: u64 = 8 * 1024 * 1024;
    let extension = source
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default();
    let title = source
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("Letra importada");
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    let id = format!("import-{:032x}", u128::from_be_bytes(bytes));
    let mut text = String::new();
    File::open(source)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_string(&mut text))
        .map_err(|error| format!("No se pudo leer la letra: {error}"))?;
    if text.len() as u64 > MAX_BYTES {
        return Err("El archivo supera 8 MiB.".to_owned());
    }
    let show = match extension.to_ascii_lowercase().as_str() {
        "txt" => ih_import::plain_text(&id, title, &text).map_err(|error| error.to_string()),
        "cho" | "chordpro" => {
            ih_import::chordpro(&id, title, &text).map_err(|error| error.to_string())
        }
        "pro4" | "pro5" | "pro6" => {
            ih_import::propresenter(&id, title, &text).map_err(|error| error.to_string())
        }
        "xml" => ih_import::openlyrics(&id, &text).map_err(|error| error.to_string()),
        _ => {
            return Err(
                "Selecciona un archivo .txt, .cho, .chordpro, .xml, .pro4, .pro5 o .pro6."
                    .to_owned(),
            );
        }
    }?;
    let folder = root.join(SHOWS_FOLDER);
    fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let output = folder.join(format!("{id}.show"));
    ih_import::write_import(&show, output.as_std_path())
        .map_err(|error| format!("No se pudo guardar la letra: {error}"))?;
    let refreshed = open_root(root).map_err(|error| {
        format!("Se guardó {output}, pero no se pudo actualizar la biblioteca: {error}")
    })?;
    Ok((
        show.show
            .name
            .typed()
            .cloned()
            .unwrap_or_else(|| title.to_owned()),
        refreshed,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importa_txt_y_reindexa_sin_reemplazar_el_show_anterior() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let source = root.join("Prueba.txt");
        fs::write(&source, "Primera estrofa\n\nSegunda estrofa").unwrap();

        let (name, catalog) = import_file(root, source.as_std_path()).unwrap();
        assert_eq!(name, "Prueba");
        assert_eq!(catalog.list_shows().len(), 1);
        let first = catalog.list_shows()[0].path.clone();
        let original = fs::read(&first).unwrap();

        let (_, catalog) = import_file(root, source.as_std_path()).unwrap();
        assert_eq!(catalog.list_shows().len(), 2);
        assert_eq!(fs::read(first).unwrap(), original);
    }
}
