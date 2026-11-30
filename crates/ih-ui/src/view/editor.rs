use super::{CANVAS, CARD, Console, LINE, MUTED, PREVIEW, TEXT, action_button, window_options};
use crate::size::WindowSize;
use gpui::{
    Context, FocusHandle, KeyDownEvent, MouseButton, Render, WeakEntity, Window, div, prelude::*,
    px, rgb,
};
use ih_core::{ShowEditor, ShowId, TextAddress};

pub(super) struct EditorWindow {
    parent: WeakEntity<Console>,
    show_id: ShowId,
    focus: FocusHandle,
    document: Option<ShowEditor>,
    fields: Vec<TextAddress>,
    field: usize,
    text: String,
    select_all: bool,
    message: String,
}

impl Console {
    pub(super) fn open_editor(&mut self, cx: &mut Context<Self>) {
        if self.folder_pending {
            return;
        }
        if let Some(handle) = self.editor
            && handle
                .update(cx, |editor, window, _| {
                    window.activate_window();
                    editor.focus.focus(window);
                })
                .is_ok()
        {
            return;
        }
        let Some(path) = self.library.data_path().map(ToOwned::to_owned) else {
            return;
        };
        let Some(id) = self.library.loaded_show_id().and_then(ShowId::new) else {
            return;
        };
        let parent = cx.weak_entity();
        let mut options = window_options(
            WindowSize {
                width: 760,
                height: 380,
            },
            cx,
        );
        if let Some(titlebar) = &mut options.titlebar {
            titlebar.title = Some("Iglesia Hub · Editor".into());
        }
        match cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                let mut editor = EditorWindow {
                    parent,
                    show_id: id,
                    focus: cx.focus_handle(),
                    document: None,
                    fields: Vec::new(),
                    field: 0,
                    text: String::new(),
                    select_all: false,
                    message: "Abriendo presentación…".to_owned(),
                };
                editor.focus.focus(window);
                editor.load(path, cx);
                editor
            })
        }) {
            Ok(handle) => {
                self.editor = Some(handle);
                self.editor_error = None;
            }
            Err(error) => {
                self.editor_error = Some(error.to_string());
            }
        }
        self.wake_stage(cx);
        cx.notify();
    }

    fn refresh_edited(&mut self, id: &ShowId, cx: &mut Context<Self>) {
        self.search_epoch += 1;
        self.search_index = None;
        self.search_result = None;
        if self.library.loaded_show_id() == Some(id.as_str())
            && let Some(index) = self
                .library
                .cards()
                .iter()
                .enumerate()
                .find_map(|(index, _)| self.library.is_selected(index).then_some(index))
        {
            self.library.clear_selection();
            if let crate::library::Choice::Load(job) = self.library.select(index, false) {
                self.spawn_load(job, cx);
            }
        }
        self.wake_stage(cx);
        cx.notify();
    }
}

impl EditorWindow {
    fn load(&mut self, path: camino::Utf8PathBuf, cx: &mut Context<Self>) {
        let id = self.show_id.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { ShowEditor::open(&path, &id) })
                .await;
            let _ = this.update(cx, |editor, cx| {
                match result {
                    Ok(document) => {
                        editor.fields = document.text_addresses();
                        editor.document = Some(document);
                        editor.reset_field();
                        editor.message = "Ctrl+A para reemplazar el texto del campo".to_owned();
                    }
                    Err(error) => editor.message = error.to_string(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn reset_field(&mut self) {
        self.text = self
            .document
            .as_ref()
            .and_then(|document| {
                if self.field == 0 {
                    document.title()
                } else {
                    document.text(self.fields.get(self.field - 1)?)
                }
            })
            .unwrap_or_default()
            .to_owned();
        self.select_all = false;
    }

    fn apply(&mut self) -> bool {
        let Some(document) = &mut self.document else {
            return false;
        };
        if self.field == 0 {
            if document.title().unwrap_or_default() != self.text {
                document.rename(self.text.clone());
            }
        } else {
            let address = &self.fields[self.field - 1];
            if document.text(address).unwrap_or_default() != self.text
                && let Err(error) = document.edit_text(address.clone(), self.text.clone())
            {
                self.message = error.to_string();
                return false;
            }
        }
        true
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.apply() {
            self.field = if forward {
                (self.field + 1).min(self.fields.len())
            } else {
                self.field.saturating_sub(1)
            };
            self.reset_field();
            self.message.clear();
        }
        cx.notify();
    }

    fn history(&mut self, redo: bool, cx: &mut Context<Self>) {
        if self.apply() {
            if let Some(document) = &mut self.document {
                let changed = if redo {
                    document.redo()
                } else {
                    document.undo()
                };
                self.message = if changed {
                    "Historial actualizado".to_owned()
                } else {
                    "Sin cambios en esa dirección".to_owned()
                };
            }
            self.reset_field();
        }
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.apply() {
            cx.notify();
            return;
        }
        let Some(mut document) = self.document.take() else {
            return;
        };
        self.message = "Guardando…".to_owned();
        cx.notify();
        let parent = self.parent.clone();
        let id = self.show_id.clone();
        cx.spawn(async move |this, cx| {
            let (result, document) = cx
                .background_executor()
                .spawn(async move { (document.save(), document) })
                .await;
            if result.is_ok() {
                let _ = parent.update(cx, |console, cx| console.refresh_edited(&id, cx));
            }
            let _ = this.update(cx, |editor, cx| {
                editor.document = Some(document);
                editor.message = match result {
                    Ok(()) => "Presentación guardada".to_owned(),
                    Err(error) => error.to_string(),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.document.is_none() {
            return;
        }
        let key = &event.keystroke;
        match key.key.as_str() {
            "s" if key.modifiers.control => self.save(cx),
            "z" if key.modifiers.control => self.history(key.modifiers.shift, cx),
            "a" if key.modifiers.control => self.select_all = true,
            "backspace" => {
                if std::mem::take(&mut self.select_all) {
                    self.text.clear();
                } else {
                    self.text.pop();
                }
            }
            "v" if key.modifiers.control => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.append(&text);
                }
            }
            _ if !key.modifiers.control && !key.modifiers.platform => {
                if let Some(text) = &key.key_char {
                    self.append(text);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn append(&mut self, text: &str) {
        if std::mem::take(&mut self.select_all) {
            self.text.clear();
        }
        self.text
            .extend(text.chars().filter(|character| !character.is_control()));
    }
}

impl Render for EditorWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut form = div()
            .id("editor-presentacion")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|editor, event: &KeyDownEvent, _, cx| editor.key(event, cx)))
            .size_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(20.))
            .bg(rgb(CANVAS))
            .text_color(rgb(TEXT))
            .child(format!("Presentación {}", self.show_id));
        if self.document.is_some() {
            let label = if let Some(address) = self
                .field
                .checked_sub(1)
                .and_then(|index| self.fields.get(index))
            {
                format!(
                    "Diapositiva {} · Ítem {} · Línea {} · Fragmento {}",
                    address.slide,
                    address.item + 1,
                    address.line + 1,
                    address.run + 1
                )
            } else {
                "Título".to_owned()
            };
            form = form
                .child(label)
                .child(
                    div()
                        .id("texto-editor")
                        .min_h(px(44.))
                        .p(px(8.))
                        .bg(rgb(CARD))
                        .border_1()
                        .border_color(rgb(if self.select_all { PREVIEW } else { LINE }))
                        .child(self.text.clone())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|editor, _, window, cx| {
                                editor.focus.focus(window);
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(action_button(
                            "editor-anterior",
                            "Anterior",
                            CARD,
                            TEXT,
                            cx.listener(|editor, _, _, cx| editor.step(false, cx)),
                        ))
                        .child(action_button(
                            "editor-siguiente",
                            "Siguiente",
                            CARD,
                            TEXT,
                            cx.listener(|editor, _, _, cx| editor.step(true, cx)),
                        ))
                        .child(action_button(
                            "editor-deshacer",
                            "Deshacer",
                            CARD,
                            TEXT,
                            cx.listener(|editor, _, _, cx| editor.history(false, cx)),
                        ))
                        .child(action_button(
                            "editor-rehacer",
                            "Rehacer",
                            CARD,
                            TEXT,
                            cx.listener(|editor, _, _, cx| editor.history(true, cx)),
                        ))
                        .child(action_button(
                            "editor-guardar",
                            "Guardar",
                            PREVIEW,
                            CANVAS,
                            cx.listener(|editor, _, _, cx| editor.save(cx)),
                        )),
                );
        }
        form.child(div().text_color(rgb(MUTED)).child(self.message.clone()))
    }
}
