use super::{CANVAS, CARD, Console, LINE, MUTED, TEXT, action_button, window_options};
use crate::{
    library::{Piece, PieceSlide},
    size::WindowSize,
};
use gpui::{
    Context, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, Render, WeakEntity, Window,
    div, prelude::*, px, rgb,
};
use std::sync::Arc;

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
    pending: bool,
    message: String,
}

impl Console {
    pub(super) fn open_scripture(&mut self, cx: &mut Context<Self>) {
        if self.folder_pending {
            return;
        }
        if let Some(handle) = self.scripture
            && handle
                .update(cx, |scripture, window, _| {
                    window.activate_window();
                    scripture.focus.focus(window);
                })
                .is_ok()
        {
            return;
        }
        let Some(bible) = self.library.loaded_bible().cloned() else {
            return;
        };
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
                    pending: false,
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
        if self.pending || query.is_empty() {
            return;
        }
        self.pending = true;
        self.results.clear();
        self.message = "Buscando…".to_owned();
        let bible = self.bible.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let bible = bible.file.bible().as_valid().ok_or("Biblia no válida")?;
                    lookup(bible, &query)
                })
                .await;
            let _ = this.update(cx, |scripture, cx| {
                scripture.pending = false;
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
        })
        .detach();
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.pending {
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
