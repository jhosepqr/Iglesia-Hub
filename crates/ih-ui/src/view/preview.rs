use std::path::PathBuf;

use gpui::{Context, Task};
use ih_media::{PreviewControl, VideoPlayback, VideoUpdate};

use super::{Console, Monitor, video_image};

#[derive(Default)]
pub(super) struct PreviewVideo {
    path: Option<PathBuf>,
    task: Option<Task<()>>,
    control: PreviewControl,
    pub playing: bool,
    pub finished: bool,
    pub error: Option<String>,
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
            self.start_video_preview(path, false, cx);
        }
    }

    pub(super) fn toggle_video_preview(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.preview_video.path.clone() else {
            return;
        };
        if self.preview_video.finished {
            self.start_video_preview(path, true, cx);
        } else {
            self.preview_video.playing = !self.preview_video.playing;
            self.preview_video
                .control
                .set_playing(self.preview_video.playing);
        }
        self.wake_stage(cx);
    }

    fn start_video_preview(&mut self, path: PathBuf, playing: bool, cx: &mut Context<Self>) {
        let control = PreviewControl::default();
        control.set_playing(playing);
        self.preview_video = PreviewVideo {
            path: Some(path.clone()),
            control: control.clone(),
            playing,
            ..Default::default()
        };
        self.preview_video.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { VideoPlayback::open_preview(&path, control) })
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
                    Some(VideoUpdate::Frame(bytes)) if !closed => {
                        let Some(frame) = video_image(&bytes) else {
                            continue;
                        };
                        if this
                            .update(cx, |console, cx| {
                                console.preview_surface.update(cx, |surface, cx| {
                                    surface.frame = Some(frame);
                                    cx.notify();
                                });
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
        self.wake_stage(cx);
    }
}
