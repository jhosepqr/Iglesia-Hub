use std::{path::PathBuf, sync::Arc};

use gpui::{Context, Entity, MouseDownEvent, RenderImage, Task, div, prelude::*, px, rgb};
use ih_render::DocumentPage;

use super::{CARD, Console, MUTED, Monitor, TEXT, VideoSurface, action_button};

pub(super) struct DocumentPreview {
    requested: Option<(PathBuf, usize)>,
    loaded: Option<(PathBuf, DocumentPage)>,
    task: Option<Task<()>>,
    error: Option<String>,
    pub(super) surface: Entity<VideoSurface>,
}

impl DocumentPreview {
    pub(super) fn new(cx: &mut Context<Console>) -> Self {
        Self {
            requested: None,
            loaded: None,
            task: None,
            error: None,
            surface: cx.new(|_| VideoSurface::default()),
        }
    }
}

impl Console {
    pub(super) fn sync_document_preview(&mut self, cx: &mut Context<Self>) {
        let requested = match self.state.preview_monitor() {
            Monitor::Document { path, page } => Some((path, page)),
            _ => None,
        };
        if requested == self.document.requested {
            return;
        }
        self.document.requested.clone_from(&requested);
        self.document.task = None;
        self.document.error = None;
        self.document.surface.update(cx, |surface, cx| {
            surface.frame = None;
            cx.notify();
        });
        let Some((path, index)) = requested else {
            self.document.loaded = None;
            return;
        };
        let cached = self
            .document
            .loaded
            .as_ref()
            .filter(|(source, _)| *source == path)
            .map(|(_, document)| document.clone());
        if cached.is_none() {
            self.document.loaded = None;
        }
        self.document.task = Some(cx.spawn(async move |this, cx| {
            let source = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let document = match cached {
                        Some(document) => document,
                        None => DocumentPage::open(&source).map_err(|error| error.to_string())?,
                    };
                    let page = document
                        .step(index as isize)
                        .ok_or("Página no disponible.")?;
                    let raster = page.rasterize().map_err(|error| error.to_string())?;
                    let pixels =
                        image::RgbaImage::from_raw(raster.width, raster.height, raster.bgra)
                            .ok_or("La página no se pudo componer.")?;
                    Ok::<_, String>((
                        document,
                        Arc::new(RenderImage::new([image::Frame::new(pixels)])),
                    ))
                })
                .await;
            let _ = this.update(cx, |console, cx| {
                match result {
                    Ok((document, frame)) => {
                        console.document.loaded = Some((path, document));
                        console.document.surface.update(cx, |surface, cx| {
                            surface.frame = Some(frame);
                            cx.notify();
                        });
                    }
                    Err(error) => console.document.error = Some(error),
                }
                console.board.update(cx, |_, cx| cx.notify());
            });
        }));
    }

    pub(super) fn document_pixels(&self, cx: &Context<Self>) -> Option<Arc<RenderImage>> {
        self.document.surface.read(cx).frame.clone()
    }

    pub(super) fn step_document(&mut self, offset: isize, cx: &mut Context<Self>) {
        let Some((_, index)) = self.document.requested.as_ref() else {
            return;
        };
        let Some((_, document)) = &self.document.loaded else {
            return;
        };
        let Some(next) = index
            .checked_add_signed(offset)
            .filter(|next| *next < document.count())
        else {
            return;
        };
        self.state.set_document_page(next);
        self.wake_stage(cx);
    }

    pub(super) fn document_controls(&self, index: usize, cx: &mut Context<Self>) -> gpui::Div {
        let mut row = div().flex().items_center().gap(px(8.));
        if let Some(error) = &self.document.error {
            return row
                .flex_wrap()
                .child(div().text_color(rgb(super::PROGRAM)).child(error.clone()))
                .child(action_button(
                    "reintentar-documento",
                    "Reintentar",
                    CARD,
                    TEXT,
                    cx.listener(|console, _: &MouseDownEvent, _, cx| {
                        console.document.requested = None;
                        console.document.loaded = None;
                        console.wake_stage(cx);
                    }),
                ));
        }
        let Some((_, document)) = &self.document.loaded else {
            return row.text_color(rgb(MUTED)).child("Abriendo documento…");
        };
        if index > 0 {
            row = row.child(action_button(
                "pagina-anterior",
                "Anterior",
                CARD,
                TEXT,
                cx.listener(|console, _: &MouseDownEvent, window, cx| {
                    console.focus.focus(window);
                    console.step_document(-1, cx);
                }),
            ));
        }
        row = row.child(div().text_color(rgb(MUTED)).child(format!(
            "Página {} de {}",
            index + 1,
            document.count()
        )));
        if index + 1 < document.count() {
            row = row.child(action_button(
                "pagina-siguiente",
                "Siguiente",
                CARD,
                TEXT,
                cx.listener(|console, _: &MouseDownEvent, window, cx| {
                    console.focus.focus(window);
                    console.step_document(1, cx);
                }),
            ));
        }
        row
    }
}
