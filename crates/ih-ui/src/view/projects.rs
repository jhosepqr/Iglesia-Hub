use super::{CARD, Console, MUTED, TEXT, action_button};
use crate::library::{Piece, PieceSlide};
use gpui::{AnyElement, Context, MouseButton, MouseDownEvent, div, prelude::*, px, rgb};
use ih_core::{Command, Direction, EngineHandle, PreparedProject, Snapshot};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::oneshot;

pub(super) struct ProjectPanel {
    choices: Vec<(String, String)>,
    engine: Option<(Runtime, EngineHandle)>,
    expanded: bool,
    pending: bool,
    snapshot: Option<Snapshot>,
    error: Option<String>,
}

impl ProjectPanel {
    pub(super) fn new(choices: Vec<(String, String)>) -> Self {
        Self {
            choices,
            engine: None,
            expanded: false,
            pending: false,
            snapshot: None,
            error: None,
        }
    }

    pub(super) fn is_active(&self) -> bool {
        self.snapshot.is_some()
    }

    pub(super) fn is_pending(&self) -> bool {
        self.pending
    }

    pub(super) fn leave(&mut self) {
        self.snapshot = None;
        self.error = None;
    }

    fn engine(&mut self) -> Result<EngineHandle, std::io::Error> {
        if let Some((_, engine)) = &self.engine {
            return Ok(engine.clone());
        }
        let runtime = Builder::new_multi_thread().worker_threads(1).build()?;
        let engine = {
            let _guard = runtime.enter();
            EngineHandle::spawn()
        };
        self.engine = Some((runtime, engine.clone()));
        Ok(engine)
    }
}

async fn send(engine: &EngineHandle, command: Command) -> Result<Snapshot, String> {
    engine
        .try_send(command)
        .map_err(|error| error.to_string())?;
    let (reply, result) = oneshot::channel();
    engine
        .try_send(Command::RequestSnapshot { reply })
        .map_err(|error| error.to_string())?;
    result.await.map_err(|error| error.to_string())
}

impl Console {
    fn open_project(&mut self, id: String, cx: &mut Context<Self>) {
        if self.projects.pending || self.folder_pending {
            return;
        }
        let Some(path) = self.library.data_path().map(ToOwned::to_owned) else {
            return;
        };
        let engine = match self.projects.engine() {
            Ok(engine) => engine,
            Err(error) => {
                self.finish_project(Err(error.to_string()), cx);
                return;
            }
        };
        self.projects.pending = true;
        self.projects.error = None;
        self.library.clear_selection();
        self.wake_stage(cx);
        cx.spawn(async move |this, cx| {
            let project = cx
                .background_executor()
                .spawn(async move { PreparedProject::open(&path, &id) })
                .await;
            let result = match project {
                Ok(prepared) => send(&engine, Command::OpenProject(prepared)).await,
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update(cx, |console, cx| console.finish_project(result, cx));
        })
        .detach();
    }

    pub(super) fn step_project(&mut self, direction: Direction, cx: &mut Context<Self>) {
        if self.projects.pending || self.folder_pending {
            return;
        }
        let Some((_, engine)) = &self.projects.engine else {
            return;
        };
        let engine = engine.clone();
        self.projects.pending = true;
        cx.spawn(async move |this, cx| {
            let result = send(&engine, Command::Advance(direction)).await;
            let _ = this.update(cx, |console, cx| console.finish_project(result, cx));
        })
        .detach();
    }

    fn finish_project(&mut self, result: Result<Snapshot, String>, cx: &mut Context<Self>) {
        self.projects.pending = false;
        match result {
            Ok(snapshot) => {
                self.projects.error = None;
                if self.projects.snapshot.as_ref() != Some(&snapshot) {
                    if let Some((cue, slide)) = snapshot
                        .cue
                        .as_ref()
                        .and_then(|cue| Some((cue, cue.slide.as_ref()?)))
                    {
                        self.state.install_preview(Piece {
                            title: cue.item_id.clone(),
                            artist: String::new(),
                            slides: vec![PieceSlide {
                                group: String::new(),
                                lines: slide.lines.clone(),
                            }],
                        });
                    } else {
                        self.state.clear_preview();
                        if let Some(cue) = &snapshot.cue
                            && let Some(root) = self.library.data_path()
                        {
                            let path = root.join(&cue.item_id).into_std_path_buf();
                            match cue.kind.as_str() {
                                "image" => self.state.preview_image(path),
                                "video" => self.state.preview_video(path),
                                "audio" => self.state.preview_audio(path),
                                "pdf" | "ppt" => {
                                    self.state
                                        .preview_media_list(vec![super::Monitor::Document {
                                            path,
                                            page: 0,
                                        }])
                                }
                                _ => {}
                            }
                        }
                    }
                    self.projects.snapshot = Some(snapshot);
                }
            }
            Err(error) => self.projects.error = Some(error),
        }
        self.wake_stage(cx);
        cx.notify();
    }

    pub(super) fn project_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.projects.choices.is_empty() {
            return None;
        }
        let mut row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(action_button(
                "proyectos",
                "Proyectos",
                CARD,
                TEXT,
                cx.listener(|console, _: &MouseDownEvent, _, cx| {
                    console.projects.expanded = !console.projects.expanded;
                    console.wake_stage(cx);
                    cx.notify();
                }),
            ));
        if self.projects.expanded {
            for (index, (id, title)) in self.projects.choices.iter().enumerate() {
                let id = id.clone();
                row = row.child(
                    div()
                        .id(("abrir-proyecto", index))
                        .bg(rgb(CARD))
                        .p(px(8.))
                        .cursor_pointer()
                        .child(title.clone())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |console, _, window, cx| {
                                console.focus.focus(window);
                                console.open_project(id.clone(), cx);
                            }),
                        ),
                );
            }
        }
        if let Some(snapshot) = &self.projects.snapshot {
            let status = match &snapshot.cue {
                Some(cue) => {
                    let name = cue
                        .slide
                        .as_ref()
                        .map_or(cue.kind.as_str(), |slide| slide.id.as_str());
                    format!("Ítem {} · {} · {}", cue.item_index + 1, cue.item_id, name)
                }
                None => "Proyecto vacío".to_owned(),
            };
            row = row
                .child(action_button(
                    "proyecto-anterior",
                    "Anterior",
                    CARD,
                    TEXT,
                    cx.listener(|console, _: &MouseDownEvent, _, cx| {
                        console.step_project(Direction::Previous, cx)
                    }),
                ))
                .child(action_button(
                    "proyecto-siguiente",
                    "Siguiente",
                    CARD,
                    TEXT,
                    cx.listener(|console, _: &MouseDownEvent, _, cx| {
                        console.step_project(Direction::Next, cx)
                    }),
                ))
                .child(div().text_color(rgb(MUTED)).child(status));
        }
        if self.projects.pending {
            row = row.child("Abriendo proyecto…");
        }
        if let Some(error) = &self.projects.error {
            row = row.child(error.clone());
        }
        Some(row.into_any_element())
    }
}
