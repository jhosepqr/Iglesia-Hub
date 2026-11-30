//! Decodificación de video local con FFmpeg. Conserva solo el último cuadro.

use std::{
    io::{self, Read},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::watch;

pub const WIDTH: u32 = 640;
pub const HEIGHT: u32 = 360;
const FRAME_BYTES: usize = (WIDTH * HEIGHT * 4) as usize;

#[derive(Debug, Clone)]
pub enum VideoUpdate {
    Frame(Arc<[u8]>),
    Finished,
    Failed(String),
}

/// Mantiene el proceso vivo hasta que se cambia de fuente o se cierra la salida.
pub struct VideoPlayback {
    child: Arc<Mutex<Child>>,
}

impl VideoPlayback {
    pub fn open(path: &Path) -> io::Result<(Self, watch::Receiver<Option<VideoUpdate>>)> {
        let path = path.canonicalize()?;
        if !path.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "el video debe ser un archivo",
            ));
        }
        let executable = std::env::var_os("IH_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let mut command = Command::new(executable);
        command
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-re", "-threads", "2",
                "-protocol_whitelist", "file,pipe", "-i"])
            .arg(path)
            .args(["-an", "-sn", "-dn", "-map", "0:v:0", "-vf",
                "scale=640:360:force_original_aspect_ratio=decrease,pad=640:360:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=24",
                "-threads", "1", "-pix_fmt", "bgra", "-f", "rawvideo", "pipe:1"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        Self::from_child(command.spawn()?)
    }

    fn from_child(mut child: Child) -> io::Result<(Self, watch::Receiver<Option<VideoUpdate>>)> {
        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("FFmpeg no abrió la salida de video"));
        };
        let child = Arc::new(Mutex::new(child));
        let worker_child = child.clone();
        let playback = Self { child };
        let (updates, receiver) = watch::channel(None);
        std::thread::Builder::new()
            .name("ih-video".into())
            .spawn(move || {
                loop {
                    let mut bytes = vec![0; FRAME_BYTES];
                    match stdout.read_exact(&mut bytes) {
                        Ok(()) => {
                            if updates
                                .send(Some(VideoUpdate::Frame(bytes.into())))
                                .is_err()
                            {
                                stop(&worker_child);
                                return;
                            }
                        }
                        Err(error) => {
                            if error.kind() != io::ErrorKind::UnexpectedEof {
                                stop(&worker_child);
                                let _ = updates.send(Some(VideoUpdate::Failed(error.to_string())));
                                return;
                            }
                            let status = wait_for_exit(&worker_child);
                            let message = match status {
                                Ok(status) if status.success() => VideoUpdate::Finished,
                                Ok(status) => {
                                    VideoUpdate::Failed(format!("FFmpeg terminó con {status}"))
                                }
                                Err(error) => VideoUpdate::Failed(error.to_string()),
                            };
                            let _ = updates.send(Some(message));
                            return;
                        }
                    }
                }
            })?;
        Ok((playback, receiver))
    }
}

impl Drop for VideoPlayback {
    fn drop(&mut self) {
        stop(&self.child);
    }
}

// The decoder can close stdout before exiting. Release the lock between
// polls so dropping playback can still stop it when the operator cuts away.
fn wait_for_exit(child: &Mutex<Child>) -> io::Result<std::process::ExitStatus> {
    loop {
        if let Some(status) = child
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .try_wait()?
        {
            return Ok(status);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn stop(child: &Mutex<Child>) {
    let mut child = child.lock().unwrap_or_else(|error| error.into_inner());
    let _ = child.kill();
    let _ = child.wait();
}

/// Reproducción local de una pista independiente con FFplay.
pub struct AudioPlayback(Child);

impl AudioPlayback {
    pub fn open(path: &Path) -> io::Result<Self> {
        let path = path.canonicalize()?;
        if !path.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "el audio debe ser un archivo",
            ));
        }
        let executable = std::env::var_os("IH_FFPLAY").unwrap_or_else(|| "ffplay".into());
        let mut command = Command::new(executable);
        command
            .args([
                "-nodisp",
                "-autoexit",
                "-hide_banner",
                "-loglevel",
                "error",
                "-vn",
                "-protocol_whitelist",
                "file,pipe",
                "-i",
            ])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        Ok(Self(command.spawn()?))
    }

    pub fn status(&mut self) -> io::Result<Option<std::process::ExitStatus>> {
        self.0.try_wait()
    }
}

impl Drop for AudioPlayback {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn playback_stops_if_decoder_closes_its_output_before_exiting() {
        let child = Command::new("sh")
            .args(["-c", "exec 1>&-; exec sleep 30"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (playback, _updates) = VideoPlayback::from_child(child).unwrap();
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(playback);
            done.send(()).unwrap();
        });
        finished.recv_timeout(Duration::from_secs(3)).unwrap();
    }
}
