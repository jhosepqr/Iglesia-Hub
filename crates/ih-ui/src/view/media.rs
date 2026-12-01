use super::Console;
use crate::state::Monitor;
use gpui::{Context, PathPromptOptions};
use std::path::PathBuf;

impl Console {
    pub(super) fn choose_media(&mut self, cx: &mut Context<Self>) {
        if self.media_pending || self.folder_pending || self.projects.is_pending() {
            return;
        }
        self.media_pending = true;
        self.media_open_error = None;
        let epoch = self.folder_epoch;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Selecciona una imagen, video o archivo de audio".into()),
        });
        cx.spawn(async move |this, cx| {
            let opened = match selection.await {
                Ok(Ok(paths)) => match paths.and_then(|paths| paths.into_iter().next()) {
                    Some(path) => {
                        cx.background_executor()
                            .spawn(async move { classify(path).map(Some) })
                            .await
                    }
                    None => Ok(None),
                },
                Ok(Err(error)) => Err(error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update(cx, |console, cx| {
                console.media_pending = false;
                if console.folder_epoch != epoch || console.projects.is_pending() {
                    return;
                }
                match opened {
                    Ok(Some(medium)) => console.preview_opened_media(medium),
                    Ok(None) => {}
                    Err(error) => console.media_open_error = Some(error),
                }
                console.wake_stage(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn preview_opened_media(&mut self, medium: Monitor) {
        self.projects.leave();
        self.library.clear_selection();
        match medium {
            Monitor::Image(path) => self.state.preview_image(path),
            Monitor::Video(path) => self.state.preview_video(path),
            Monitor::Audio(path) => self.state.preview_audio(path),
            _ => {}
        }
    }
}

fn classify(path: PathBuf) -> Result<Monitor, String> {
    if !path.is_file() {
        return Err("El medio seleccionado no está disponible.".to_owned());
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "webp" => Ok(Monitor::Image(path)),
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" => Ok(Monitor::Video(path)),
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" => Ok(Monitor::Audio(path)),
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
}
