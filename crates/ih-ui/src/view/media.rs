use super::{CARD, Console, INK, MUTED, PREVIEW, TEXT, action_button};
use crate::state::Monitor;
use gpui::{AnyElement, Context, MouseDownEvent, PathPromptOptions, div, prelude::*, px, rgb};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

impl Console {
    pub(super) fn choose_media(&mut self, cx: &mut Context<Self>) {
        self.choose_media_paths(false, cx);
    }

    fn choose_media_paths(&mut self, folders: bool, cx: &mut Context<Self>) {
        if self.media_pending || self.folder_pending || self.projects.is_pending() {
            return;
        }
        self.media_pending = true;
        self.media_open_error = None;
        self.media_notice = None;
        let epoch = self.folder_epoch;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: !folders,
            directories: folders,
            multiple: !folders,
            prompt: Some(
                if folders {
                    "Selecciona una carpeta con medios"
                } else {
                    "Selecciona imágenes, video, audio, PDF, PowerPoint o una lista M3U"
                }
                .into(),
            ),
        });
        cx.spawn(async move |this, cx| {
            let opened = match selection.await {
                Ok(Ok(Some(paths))) if !paths.is_empty() => {
                    cx.background_executor()
                        .spawn(async move {
                            if folders {
                                open_media_folder(&paths[0]).map(Some)
                            } else {
                                open_selection(paths).map(Some)
                            }
                        })
                        .await
                }
                Ok(Ok(_)) => Ok(None),
                Ok(Err(error)) => Err(error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update(cx, |console, cx| {
                console.media_pending = false;
                if console.folder_epoch != epoch || console.projects.is_pending() {
                    return;
                }
                match opened {
                    Ok(Some(media)) => {
                        let index = console.session_media.len();
                        console.session_media.extend(media);
                        console.source_kind = None;
                        console.select_session_media(index);
                    }
                    Ok(None) => {}
                    Err(error) => console.media_open_error = Some(error),
                }
                console.wake_stage(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn select_session_media(&mut self, index: usize) {
        if !self.projects.is_pending() {
            self.projects.leave();
            self.library.clear_selection();
            self.state.preview_media_list(self.session_media.clone());
            self.state.select_media(index);
        }
    }

    pub(super) fn media_sources(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut groups = BTreeMap::<&Path, Vec<(usize, &Path)>>::new();
        for (index, item) in self.session_media.iter().enumerate() {
            let Some(path) = media_path(item) else {
                continue;
            };
            if let Some(parent) = path.parent() {
                groups.entry(parent).or_default().push((index, path));
            }
        }
        let selected = self
            .state
            .preview_media_position()
            .map(|(position, _)| position - 1)
            .or_else(|| {
                (self.session_media.len() == 1
                    && media_path(&self.state.preview_monitor()).is_some())
                .then_some(0)
            });
        let list = div()
            .id("lista-de-medios")
            .flex()
            .flex_col()
            .gap(px(6.))
            .flex_1()
            .overflow_y_scroll()
            .when(groups.is_empty(), |list| {
                list.child(
                    div()
                        .text_color(rgb(MUTED))
                        .child("Agrega archivos o una carpeta de medios."),
                )
            })
            .children(groups.into_iter().map(|(directory, paths)| {
                let name = directory
                    .file_name()
                    .unwrap_or(directory.as_os_str())
                    .to_string_lossy()
                    .into_owned();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_color(rgb(MUTED))
                            .text_size(px(12.))
                            .truncate()
                            .child(name),
                    )
                    .children(paths.into_iter().map(|(index, path)| {
                        let label = path
                            .file_name()
                            .unwrap_or(path.as_os_str())
                            .to_string_lossy()
                            .into_owned();
                        let (fill, ink) = if selected == Some(index) {
                            (PREVIEW, INK)
                        } else {
                            (CARD, TEXT)
                        };
                        action_button(
                            ("medio-local", index),
                            label,
                            fill,
                            ink,
                            cx.listener(move |console, _: &MouseDownEvent, window, cx| {
                                console.select_session_media(index);
                                console.focus.focus(window);
                                console.wake_stage(cx);
                            }),
                        )
                    }))
            }));
        div()
            .flex()
            .flex_col()
            .gap(px(7.))
            .flex_1()
            .min_h(px(0.))
            .child(list)
            .child(action_button(
                "carpeta-de-medios",
                "Agregar carpeta de medios",
                CARD,
                TEXT,
                cx.listener(|console, _: &MouseDownEvent, _, cx| {
                    console.choose_media_paths(true, cx)
                }),
            ))
            .when(self.session_media.len() > 1, |panel| {
                panel.child(action_button(
                    "guardar-lista-medios",
                    "Guardar lista M3U",
                    CARD,
                    TEXT,
                    cx.listener(|console, _: &MouseDownEvent, _, cx| console.save_media_list(cx)),
                ))
            })
            .into_any_element()
    }

    pub(super) fn save_media_list(&mut self, cx: &mut Context<Self>) {
        if self.media_pending {
            return;
        }
        let paths: Vec<_> = self
            .session_media
            .iter()
            .filter_map(media_path)
            .map(Path::to_path_buf)
            .collect();
        if paths.len() < 2 {
            return;
        }
        self.media_pending = true;
        self.media_open_error = None;
        self.media_notice = None;
        let root = paths[0].parent().unwrap_or_else(|| Path::new("."));
        let selection = cx.prompt_for_new_path(root, Some("Lista de medios.m3u8"));
        cx.spawn(async move |this, cx| {
            let result = match selection.await {
                Ok(Ok(Some(destination))) => {
                    cx.background_executor()
                        .spawn(async move {
                            write_playlist(&paths, &destination).map(|()| Some(destination))
                        })
                        .await
                }
                Ok(Ok(None)) => Ok(None),
                Ok(Err(error)) => Err(error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update(cx, |console, cx| {
                console.media_pending = false;
                match result {
                    Ok(Some(destination)) => {
                        console.media_notice =
                            Some(format!("Lista guardada en {}", destination.display()))
                    }
                    Ok(None) => {}
                    Err(error) => console.media_open_error = Some(error),
                }
                console.wake_stage(cx);
                cx.notify();
            });
        })
        .detach();
    }
}

fn media_path(item: &Monitor) -> Option<&Path> {
    match item {
        Monitor::Image(path) | Monitor::Video(path) | Monitor::Audio(path) => Some(path),
        Monitor::Document { path, .. } => Some(path),
        _ => None,
    }
}

fn open_media_folder(path: &Path) -> Result<Vec<Monitor>, String> {
    let mut paths = fs::read_dir(path)
        .map_err(|e| format!("No se pudo abrir la carpeta de medios: {e}"))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("No se pudo leer la carpeta de medios: {e}"))?;
    paths.sort();
    let media: Vec<_> = paths
        .into_iter()
        .filter_map(|path| classify(path).ok())
        .collect();
    if media.is_empty() {
        return Err("La carpeta no contiene archivos compatibles.".to_owned());
    }
    Ok(media)
}

fn open_selection(paths: Vec<PathBuf>) -> Result<Vec<Monitor>, String> {
    if let [path] = paths.as_slice()
        && matches!(extension(path).as_str(), "m3u" | "m3u8")
    {
        return read_playlist(path);
    }
    paths.into_iter().map(classify).collect()
}

fn read_playlist(path: &Path) -> Result<Vec<Monitor>, String> {
    const MAX_BYTES: u64 = 1024 * 1024;
    if !path.is_file() {
        return Err("La lista M3U no está disponible.".to_owned());
    }
    let mut source = String::new();
    File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_string(&mut source))
        .map_err(|error| format!("No se pudo leer la lista M3U: {error}"))?;
    if source.len() as u64 > MAX_BYTES {
        return Err("La lista M3U supera 1 MiB.".to_owned());
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut media = Vec::new();
    for (index, entry) in source.trim_start_matches('\u{feff}').lines().enumerate() {
        let entry = entry.trim();
        if entry.starts_with("#EXT-X-") || entry.contains("://") && !entry.starts_with('#') {
            return Err("La lista M3U debe contener archivos locales.".to_owned());
        }
        if entry.is_empty() || entry.starts_with('#') {
            continue;
        }
        let item = classify(parent.join(entry))
            .map_err(|error| format!("Lista M3U, línea {}. {error}", index + 1))?;
        media.push(item);
    }
    if media.is_empty() {
        return Err("La lista M3U no contiene archivos.".to_owned());
    }
    Ok(media)
}

fn write_playlist(paths: &[PathBuf], destination: &Path) -> Result<(), String> {
    if !matches!(extension(destination).as_str(), "m3u" | "m3u8") {
        return Err("La lista debe terminar en .m3u o .m3u8.".to_owned());
    }
    let destination = std::path::absolute(destination).map_err(|error| error.to_string())?;
    let parent = destination
        .parent()
        .ok_or("La lista necesita una carpeta de destino.")?;
    let mut contents = String::from("#EXTM3U\n");
    for path in paths {
        let path = std::path::absolute(path).map_err(|error| error.to_string())?;
        let path = path.strip_prefix(parent).unwrap_or(&path);
        let entry = path
            .to_str()
            .ok_or("Una ruta del medio no se puede escribir en UTF-8.")?;
        if entry.trim() != entry || entry.contains(['\r', '\n']) {
            return Err("Una ruta contiene espacios exteriores o saltos de línea.".to_owned());
        }
        if entry.starts_with('#') {
            contents.push_str("./");
        }
        contents.push_str(entry);
        contents.push('\n');
    }
    if contents.len() > 1024 * 1024 {
        return Err("La lista M3U supera 1 MiB.".to_owned());
    }
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    file.write_all(contents.as_bytes())
        .map_err(|error| error.to_string())?;
    file.as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    file.persist_noclobber(destination)
        .map_err(|error| format!("No se pudo guardar la lista: {}", error.error))?;
    Ok(())
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn classify(path: PathBuf) -> Result<Monitor, String> {
    if !path.is_file() {
        return Err("El medio seleccionado no está disponible.".to_owned());
    }
    match extension(&path).as_str() {
        "png" | "jpg" | "jpeg" | "webp" => Ok(Monitor::Image(path)),
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" => Ok(Monitor::Video(path)),
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" => Ok(Monitor::Audio(path)),
        "pdf" | "ppt" | "pptx" => Ok(Monitor::Document { path, page: 0 }),
        _ => Err("El formato del medio no es compatible.".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clasifica_archivos_locales_sin_distinguir_mayusculas() {
        let directory = tempfile::tempdir().unwrap();
        let clip = directory.path().join("Clip.MP4");
        assert!(classify(clip.clone()).is_err());
        std::fs::write(&clip, []).unwrap();
        assert_eq!(classify(clip.clone()).unwrap(), Monitor::Video(clip));
        let unsupported = directory.path().join("letra.txt");
        std::fs::write(&unsupported, []).unwrap();
        assert!(classify(unsupported).is_err());
    }
    #[test]
    fn abre_lista_utf8_con_rutas_relativas_y_repeticiones() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("Uno.PNG");
        let second = dir.path().join("Canción.wav");
        std::fs::write(&first, []).unwrap();
        std::fs::write(&second, []).unwrap();
        let index = dir.path().join("orden.m3u8");
        std::fs::write(
            &index,
            "\u{feff}#EXTM3U\r\nUno.PNG\r\n#EXTINF:0,Canción\r\nCanción.wav\r\nUno.PNG",
        )
        .unwrap();
        assert_eq!(
            open_selection(vec![index.clone()]).unwrap(),
            [
                Monitor::Image(first.clone()),
                Monitor::Audio(second),
                Monitor::Image(first)
            ]
        );
        std::fs::write(&index, "https://example.invalid/clip.mp4").unwrap();
        assert!(open_selection(vec![index]).unwrap_err().contains("locales"));
    }
    #[test]
    fn guarda_la_lista_y_la_reabre_sin_reemplazar_archivos() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("Uno.PNG");
        let second = dir.path().join("Canción.wav");
        std::fs::write(&first, []).unwrap();
        std::fs::write(&second, []).unwrap();
        let index = dir.path().join("orden.m3u8");
        write_playlist(&[first.clone(), second.clone(), first.clone()], &index).unwrap();
        assert_eq!(
            read_playlist(&index).unwrap(),
            [
                Monitor::Image(first.clone()),
                Monitor::Audio(second),
                Monitor::Image(first.clone())
            ]
        );
        assert!(write_playlist(&[first], &index).is_err());
        assert_eq!(
            std::fs::read_to_string(index).unwrap(),
            "#EXTM3U\nUno.PNG\nCanción.wav\nUno.PNG\n"
        );
    }
}
