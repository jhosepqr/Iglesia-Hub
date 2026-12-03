use super::{CANVAS, CARD, Console, LINE, MUTED, TEXT, action_button, window_options};
use crate::{
    library::{Piece, PieceSlide},
    size::WindowSize,
};
use gpui::{
    Context, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, PathPromptOptions, Render,
    WeakEntity, Window, div, prelude::*, px, rgb,
};
use std::{io::Read, sync::Arc};

pub(super) const BUNDLED_BIBLE_NAME: &str = "Reina-Valera 1909";

fn bundled_bible() -> Result<ih_store::LoadedBible, String> {
    let compressed = include_bytes!("../../assets/rvr1909.fsb.gz");
    let mut fsb = Vec::new();
    flate2::read::GzDecoder::new(compressed.as_slice())
        .read_to_end(&mut fsb)
        .map_err(|error| error.to_string())?;
    let parsed = ih_model::parse_bible(&fsb).map_err(|error| error.to_string())?;
    Ok(ih_store::LoadedBible {
        file: parsed.value,
        diagnostics: parsed.diagnostics,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_bible_contains_both_testaments() {
        let file = super::bundled_bible().unwrap();
        let bible = file.file.bible().as_valid().unwrap();
        assert_eq!(bible.books.typed().unwrap().len(), 66);
        assert!(
            ih_bible::verse(bible, "Génesis", 1, 3)
                .unwrap()
                .contains("Sea la luz")
        );
        assert!(
            !ih_bible::verse(bible, "Apocalipsis", 22, 21)
                .unwrap()
                .is_empty()
        );
    }
}

#[derive(Clone)]
struct Verse {
    reference: String,
    text: String,
}

pub(super) struct ScriptureWindow {
    bible: Arc<ih_store::LoadedBible>,
    parent: WeakEntity<Console>,
    focus: FocusHandle,
    query: String,
    results: Vec<Verse>,
    lookup_task: Option<gpui::Task<()>>,
    message: String,
}

impl Console {
    pub(super) fn open_bundled_bible(&mut self, cx: &mut Context<Self>) {
        if self.bible_open_pending || self.folder_pending {
            return;
        }
        self.bible_open_pending = true;
        self.wake_stage(cx);
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async { bundled_bible() })
                .await;
            let _ = this.update(cx, |console, cx| {
                console.bible_open_pending = false;
                match loaded {
                    Ok(bible) => console.show_scripture(Arc::new(bible), cx),
                    Err(error) => {
                        console.editor_error =
                            Some(format!("No se pudo abrir Reina-Valera 1909: {error}"))
                    }
                }
                console.wake_stage(cx);
            });
        })
        .detach();
    }
    pub(super) fn choose_bible(&mut self, cx: &mut Context<Self>) {
        if self.bible_open_pending || self.folder_pending {
            return;
        }
        self.bible_open_pending = true;
        self.editor_error = None;
        let selected = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Selecciona un archivo FSB o SQLite de MyBible".into()),
        });
        self.wake_stage(cx);
        cx.spawn(async move |this, cx| {
            let result = match selected.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(path) => {
                        cx.background_executor()
                            .spawn(async move {
                                if !path.is_file() {
                                    return Err("El archivo bíblico no está disponible.".to_owned());
                                }
                                let filename = path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_lowercase();
                                let loaded = if filename.ends_with(".fsb") {
                                    let path =
                                        camino::Utf8PathBuf::from_path_buf(path).map_err(|_| {
                                            "La ruta de la Biblia no está en UTF-8.".to_owned()
                                        })?;
                                    ih_store::read_local_bible(&path)
                                        .map_err(|error| error.to_string())?
                                } else if [".sqlite", ".sqlite3", ".sqlite.gz", ".sqlite3.gz"]
                                    .iter()
                                    .any(|ext| filename.ends_with(ext))
                                {
                                    ih_store::read_mybible(&path, filename.ends_with(".gz"))
                                        .map_err(|error| error.to_string())?
                                } else {
                                    return Err(
                                        "Selecciona un archivo FSB o SQLite de MyBible.".to_owned()
                                    );
                                };
                                if loaded.file.bible().as_valid().is_none() {
                                    return Err("Biblia no válida.".to_owned());
                                }
                                Ok(Some(loaded))
                            })
                            .await
                    }
                    None => Ok(None),
                },
                Ok(Ok(None)) => Ok(None),
                Ok(Err(error)) => Err(error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update(cx, |console, cx| {
                console.bible_open_pending = false;
                match result {
                    Ok(Some(bible)) => console.show_scripture(Arc::new(bible), cx),
                    Ok(None) => {}
                    Err(error) => {
                        console.editor_error = Some(format!("No se pudo abrir la Biblia: {error}"))
                    }
                }
                console.wake_stage(cx);
            });
        })
        .detach();
    }

    pub(super) fn open_scripture(&mut self, cx: &mut Context<Self>) {
        if self.folder_pending {
            return;
        }
        let Some(bible) = self.library.loaded_bible().cloned() else {
            return;
        };
        self.show_scripture(bible, cx);
    }

    fn show_scripture(&mut self, bible: Arc<ih_store::LoadedBible>, cx: &mut Context<Self>) {
        if let Some(handle) = self.scripture
            && handle
                .update(cx, |scripture, window, cx| {
                    if !Arc::ptr_eq(&scripture.bible, &bible) {
                        scripture.bible = bible.clone();
                        scripture.query.clear();
                        scripture.results.clear();
                        scripture.message.clear();
                        scripture.lookup_task = None;
                        cx.notify();
                    }
                    window.activate_window();
                    scripture.focus.focus(window);
                })
                .is_ok()
        {
            return;
        }
        let parent = cx.weak_entity();
        let mut options = window_options(
            WindowSize {
                width: 760,
                height: 600,
            },
            cx,
        );
        if let Some(titlebar) = &mut options.titlebar {
            titlebar.title = Some("Iglesia Hub · Biblia".into());
        }
        match cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                let focus = cx.focus_handle();
                focus.focus(window);
                ScriptureWindow {
                    bible,
                    parent,
                    focus,
                    query: String::new(),
                    results: Vec::new(),
                    lookup_task: None,
                    message: String::new(),
                }
            })
        }) {
            Ok(handle) => {
                self.scripture = Some(handle);
                self.editor_error = None;
            }
            Err(error) => self.editor_error = Some(error.to_string()),
        }
        self.wake_stage(cx);
        cx.notify();
    }
}

fn lookup(bible: &ih_model::Bible, query: &str) -> Result<Vec<Verse>, String> {
    if let Some((book, numbers)) = query.rsplit_once(' ')
        && let Some((chapter, verse)) = numbers.split_once(':')
        && let (Ok(chapter), Ok(verse)) = (chapter.parse(), verse.parse())
    {
        return ih_bible::verse(bible, book.trim(), chapter, verse)
            .map(|text| {
                vec![Verse {
                    reference: query.to_owned(),
                    text: text.to_owned(),
                }]
            })
            .map_err(|error| error.to_string());
    }
    Ok(ih_bible::search(bible, query)
        .into_iter()
        .take(100)
        .map(|verse| Verse {
            reference: format!("{} {}:{}", verse.book, verse.chapter, verse.verse),
            text: verse.text.to_owned(),
        })
        .collect())
}

impl ScriptureWindow {
    fn submit(&mut self, cx: &mut Context<Self>) {
        let query = self.query.trim().to_owned();
        if self.lookup_task.is_some() || query.is_empty() {
            return;
        }
        self.results.clear();
        self.message = "Buscando…".to_owned();
        let bible = self.bible.clone();
        cx.notify();
        self.lookup_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let bible = bible.file.bible().as_valid().ok_or("Biblia no válida")?;
                    lookup(bible, &query)
                })
                .await;
            let _ = this.update(cx, |scripture, cx| {
                scripture.lookup_task = None;
                match result {
                    Ok(results) => {
                        scripture.message = if results.is_empty() {
                            "Sin versículos coincidentes".to_owned()
                        } else {
                            format!("{} resultados", results.len())
                        };
                        scripture.results = results;
                    }
                    Err(error) => scripture.message = error,
                }
                cx.notify();
            });
        }));
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.lookup_task.is_some() {
            return;
        }
        let key = &event.keystroke;
        match key.key.as_str() {
            "enter" => {
                self.submit(cx);
                return;
            }
            "escape" => {
                self.query.clear();
                self.results.clear();
                self.message.clear();
            }
            "backspace" => {
                self.query.pop();
            }
            "v" if key.modifiers.control => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.query.extend(text.chars().filter(|c| !c.is_control()));
                }
            }
            _ if !key.modifiers.control && !key.modifiers.platform => {
                if let Some(text) = &key.key_char {
                    self.query.extend(text.chars().filter(|c| !c.is_control()));
                }
            }
            _ => {}
        }
        cx.notify();
    }
}

impl Render for ScriptureWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self
            .bible
            .file
            .bible()
            .as_valid()
            .and_then(|bible| bible.name.typed())
            .map(String::as_str)
            .unwrap_or("Biblia")
            .to_owned();
        let label = if self.query.is_empty() {
            "Referencia o texto (Génesis 1:3)".to_owned()
        } else {
            self.query.clone()
        };
        let mut results = div().id("resultados-biblia").flex_1().overflow_y_scroll();
        for (index, verse) in self.results.iter().enumerate() {
            let verse = verse.clone();
            results = results.child(
                div()
                    .id(("versiculo", index))
                    .p(px(10.))
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .cursor_pointer()
                    .child(verse.reference.clone())
                    .child(div().text_color(rgb(MUTED)).child(verse.text.clone()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |scripture, _, _, cx| {
                            let _ = scripture.parent.update(cx, |console, cx| {
                                if console.projects.is_pending() {
                                    return;
                                }
                                console.projects.leave();
                                console.library.clear_selection();
                                console.state.install_preview(Piece {
                                    title: verse.reference.clone(),
                                    artist: String::new(),
                                    slides: vec![PieceSlide {
                                        group: "Escritura".to_owned(),
                                        lines: vec![verse.text.clone()],
                                    }],
                                });
                                console.wake_stage(cx);
                                cx.notify();
                            });
                        }),
                    ),
            );
        }
        div()
            .id("consulta-biblica")
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|scripture, event: &KeyDownEvent, _, cx| scripture.key(event, cx)),
            )
            .size_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(20.))
            .bg(rgb(CANVAS))
            .text_color(rgb(TEXT))
            .child(title)
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("texto-biblico")
                            .flex_1()
                            .bg(rgb(CARD))
                            .p(px(12.))
                            .child(label)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|scripture, _, window, _| {
                                    scripture.focus.focus(window)
                                }),
                            ),
                    )
                    .child(action_button(
                        "buscar-versiculos",
                        "Buscar",
                        CARD,
                        TEXT,
                        cx.listener(|scripture, _: &MouseDownEvent, _, cx| scripture.submit(cx)),
                    )),
            )
            .child(self.message.clone())
            .child(results)
    }
}
