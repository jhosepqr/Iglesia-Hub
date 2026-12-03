use std::{path::PathBuf, time::Duration};

use gpui::{
    Bounds, Context, MouseButton, MouseDownEvent, Pixels, Point, Task, canvas, div, prelude::*, px,
    rgb, rgba,
};
use ih_media::{PreviewControl, VideoPlayback, VideoUpdate};

use super::{Console, Monitor, PREVIEW, TEXT, video_image};

#[derive(Default)]
pub(super) struct PreviewVideo {
    path: Option<PathBuf>,
    task: Option<Task<()>>,
    probe: Option<Task<()>>,
    scrub_task: Option<Task<()>>,
    scrub: Option<Scrub>,
    duration: Option<Duration>,
    position: Duration,
    decode_start: Duration,
    control: PreviewControl,
    pub playing: bool,
    pub finished: bool,
    pub error: Option<String>,
}

struct Scrub {
    bounds: Bounds<Pixels>,
    resume: bool,
}

impl Console {
    pub(super) fn sync_video_preview(&mut self, cx: &mut Context<Self>) {
        let path = match self.state.preview_monitor() {
            Monitor::Video(path) => Some(path),
            _ => None,
        };
        if path == self.preview_video.path {
            return;
        }
        self.preview_video = PreviewVideo::default();
        self.preview_surface.update(cx, |surface, cx| {
            surface.frame = None;
            cx.notify();
        });
        if let Some(path) = path {
            self.preview_video.path = Some(path.clone());
            self.start_video_preview(Duration::ZERO, false, cx);
            self.preview_video.probe = Some(cx.spawn(async move |this, cx| {
                let duration = cx
                    .background_executor()
                    .spawn(async move { ih_media::video_duration(&path) })
                    .await;
                let _ = this.update(cx, |console, cx| {
                    console.preview_video.duration = duration;
                    console.refresh_transport(cx);
                });
            }));
        }
    }

    pub(super) fn toggle_video_preview(&mut self, cx: &mut Context<Self>) {
        if self.preview_video.path.is_none() || self.preview_video.scrub.is_some() {
            return;
        }
        if self.preview_video.finished {
            self.start_video_preview(Duration::ZERO, true, cx);
        } else {
            self.set_preview_playing(!self.preview_video.playing);
        }
        self.refresh_transport(cx);
    }

    fn set_preview_playing(&mut self, playing: bool) {
        self.preview_video.playing = playing;
        self.preview_video.control.set_playing(playing);
    }

    fn refresh_transport(&self, cx: &mut Context<Self>) {
        self.board.update(cx, |_, cx| cx.notify());
    }

    fn start_video_preview(&mut self, position: Duration, playing: bool, cx: &mut Context<Self>) {
        let Some(path) = self.preview_video.path.clone() else {
            return;
        };
        let control = PreviewControl::default();
        control.set_playing(playing);
        let preview = &mut self.preview_video;
        preview.control = control.clone();
        preview.playing = playing;
        preview.finished = false;
        preview.error = None;
        preview.position = position;
        preview.decode_start = position;
        self.preview_video.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { VideoPlayback::open_preview_at(&path, control, position) })
                .await;
            let (_playback, mut updates) = match result {
                Ok(session) => session,
                Err(error) => {
                    let _ = this.update(cx, |console, cx| {
                        console.finish_video_preview(Some(error.to_string()), cx);
                    });
                    return;
                }
            };
            loop {
                let closed = updates.changed().await.is_err();
                let update = updates.borrow_and_update().clone();
                match update {
                    Some(VideoUpdate::PreviewFrame { pixels, number }) if !closed => {
                        let Some(frame) = video_image(&pixels) else {
                            continue;
                        };
                        if this
                            .update(cx, |console, cx| {
                                console.preview_surface.update(cx, |surface, cx| {
                                    surface.frame = Some(frame);
                                    cx.notify();
                                });
                                if console.preview_video.scrub.is_none() {
                                    let previous = console.preview_video.position;
                                    let elapsed = Duration::from_secs_f64(
                                        number as f64 / ih_media::PREVIEW_FPS,
                                    );
                                    console.preview_video.position =
                                        position.saturating_add(elapsed);
                                    if previous.as_millis() / 200
                                        != console.preview_video.position.as_millis() / 200
                                    {
                                        console.refresh_transport(cx);
                                    }
                                }
                            })
                            .is_err()
                        {
                            return;
                        }
                    }
                    update => {
                        let error = match update {
                            Some(VideoUpdate::Failed(error) | VideoUpdate::AudioFailed(error)) => {
                                Some(error)
                            }
                            _ => None,
                        };
                        let _ =
                            this.update(cx, |console, cx| console.finish_video_preview(error, cx));
                        return;
                    }
                }
            }
        }));
    }

    fn finish_video_preview(&mut self, error: Option<String>, cx: &mut Context<Self>) {
        self.preview_video.playing = false;
        self.preview_video.finished = true;
        self.preview_video.error = error;
        self.refresh_transport(cx);
    }

    pub(super) fn preview_transport(&self, cx: &mut Context<Self>) -> gpui::Div {
        let preview = &self.preview_video;
        let playing = preview.playing;
        let label = if playing {
            "Pausar previa"
        } else {
            "Reproducir previa"
        };
        let toggle = div()
            .id("play-previa")
            .w(px(28.))
            .h(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .tooltip(move |_, cx| cx.new(|_| TransportTooltip(label)).into())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|console, _: &MouseDownEvent, _, cx| {
                    console.toggle_video_preview(cx);
                }),
            )
            .child(if playing { "Ⅱ" } else { "▶" });
        let mut bar = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .py(px(4.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .bg(rgba(0x0a0d16e8))
            .text_color(rgb(TEXT))
            .text_size(px(12.))
            .when(preview.scrub.is_none(), |bar| {
                bar.invisible()
                    .group_hover("video-previa", |style| style.visible())
            })
            .child(toggle);
        if let Some(duration) = preview.duration {
            let pos = preview.position.min(duration);
            let fraction = (pos.as_secs_f64() / duration.as_secs_f64()) as f32;
            let view = cx.entity();
            bar = bar
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .h(px(24.))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .child(
                            div()
                                .h(px(3.))
                                .w_full()
                                .bg(rgba(0xffffff55))
                                .child(div().h_full().w(gpui::relative(fraction)).bg(rgb(PREVIEW))),
                        )
                        .child(
                            canvas(
                                |_, _, _| (),
                                move |bounds, _, window, _| {
                                    window.on_mouse_event(
                                        move |event: &MouseDownEvent, phase, _, cx| {
                                            if phase.bubble()
                                                && event.button == MouseButton::Left
                                                && bounds.contains(&event.position)
                                            {
                                                view.update(cx, |console, cx| {
                                                    console.begin_scrub(bounds, event.position, cx)
                                                });
                                            }
                                        },
                                    );
                                },
                            )
                            .absolute()
                            .inset_0(),
                        ),
                )
                .child(format!("{} / {}", timestamp(pos), timestamp(duration)));
        }
        bar
    }

    fn begin_scrub(
        &mut self,
        bounds: Bounds<Pixels>,
        point: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.preview_video.scrub = Some(Scrub {
            bounds,
            resume: self.preview_video.playing,
        });
        self.set_preview_playing(false);
        self.move_scrub(point, cx);
    }

    pub(super) fn move_scrub(&mut self, point: Point<Pixels>, cx: &mut Context<Self>) {
        let (Some(scrub), Some(duration)) =
            (&self.preview_video.scrub, self.preview_video.duration)
        else {
            return;
        };
        let fraction = ((point.x - scrub.bounds.origin.x) / scrub.bounds.size.width).clamp(0., 1.);
        let end = duration.saturating_sub(Duration::from_secs_f64(1.0 / ih_media::PREVIEW_FPS));
        self.preview_video.position = duration.mul_f64(f64::from(fraction)).min(end);
        if self.preview_video.scrub_task.is_none() {
            self.preview_video.scrub_task = Some(cx.spawn(async |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(90))
                    .await;
                let _ = this.update(cx, |console, cx| {
                    console.preview_video.scrub_task = None;
                    if console.preview_video.scrub.is_some()
                        && console.preview_video.position != console.preview_video.decode_start
                    {
                        console.start_video_preview(console.preview_video.position, false, cx);
                    }
                });
            }));
        }
        self.refresh_transport(cx);
    }

    pub(super) fn finish_scrub(&mut self, point: Point<Pixels>, cx: &mut Context<Self>) {
        self.move_scrub(point, cx);
        self.cancel_scrub(cx);
    }

    pub(super) fn cancel_scrub(&mut self, cx: &mut Context<Self>) {
        if let Some(scrub) = self.preview_video.scrub.take() {
            self.preview_video.scrub_task = None;
            let position = self.preview_video.position;
            if position == self.preview_video.decode_start {
                self.set_preview_playing(scrub.resume);
            } else {
                self.start_video_preview(position, scrub.resume, cx);
            }
            self.refresh_transport(cx);
        }
    }
}

struct TransportTooltip(&'static str);

impl gpui::Render for TransportTooltip {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(6.))
            .py(px(4.))
            .bg(rgb(super::CARD))
            .text_color(rgb(TEXT))
            .child(self.0)
    }
}

fn timestamp(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
