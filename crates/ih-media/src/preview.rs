use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 24);

/// Control for a single silent preview session. Create a new handle to replay.
#[derive(Clone, Default)]
pub struct PreviewControl(pub(crate) Arc<PreviewClock>);

impl PreviewControl {
    pub fn set_playing(&self, playing: bool) {
        self.0.set_playing(playing);
    }
}

#[derive(Default, PartialEq, Eq)]
enum Status {
    #[default]
    Paused,
    Playing,
    Stopped,
}

#[derive(Default)]
pub(crate) struct PreviewClock {
    status: Mutex<Status>,
    changed: Condvar,
}

impl PreviewClock {
    fn set_playing(&self, playing: bool) {
        self.set(if playing {
            Status::Playing
        } else {
            Status::Paused
        });
    }

    pub(crate) fn stop(&self) {
        self.set(Status::Stopped);
    }

    fn set(&self, next: Status) {
        let mut status = self.status.lock().unwrap();
        if *status != next && *status != Status::Stopped {
            *status = next;
            self.changed.notify_all();
        }
    }

    /// The decoder blocks on its pipe while paused. Play resumes without reading ahead.
    pub(crate) fn next_frame(&self) -> bool {
        let mut status = self.status.lock().unwrap();
        loop {
            status = self
                .changed
                .wait_while(status, |s| *s == Status::Paused)
                .unwrap();
            if *status == Status::Stopped {
                return false;
            }
            let (next, time) = self
                .changed
                .wait_timeout_while(status, FRAME_INTERVAL, |s| *s == Status::Playing)
                .unwrap();
            status = next;
            if time.timed_out() && *status == Status::Playing {
                return true;
            }
        }
    }
}
