//! Reproducción local con FFmpeg y FFplay. Conserva solo el último cuadro.

use std::{
    io::{self, Read},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::watch;

mod gain;
mod preview;
#[cfg(windows)]
mod windows_audio;
pub use gain::TrackGain;
use preview::PreviewClock;
pub use preview::PreviewControl;

pub const PREVIEW_FPS: f64 = 24.0;
pub const WIDTH: u32 = 640;
pub const HEIGHT: u32 = 360;
const AUDIO_RATE: &str = "48000";
const FRAME_BYTES: usize = (WIDTH * HEIGHT * 4) as usize;

#[derive(Debug, Clone)]
pub enum VideoUpdate {
    Frame(Arc<[u8]>),
    PreviewFrame { pixels: Arc<[u8]>, number: u64 },
    Finished,
    AudioFailed(String),
    Failed(String),
}

/// Mantiene el proceso vivo hasta que se cambia de fuente o se cierra la salida.
pub struct VideoPlayback {
    child: Arc<Mutex<Child>>,
    audio: Option<Arc<AudioOutput>>,
    audio_warning: Option<String>,
    preview_clock: Option<Arc<PreviewClock>>,
}

impl VideoPlayback {
    pub fn open(path: &Path) -> io::Result<(Self, watch::Receiver<Option<VideoUpdate>>)> {
        Self::open_with_gain(path, TrackGain::default())
    }

    pub fn open_with_gain(
        path: &Path,
        gain: TrackGain,
    ) -> io::Result<(Self, watch::Receiver<Option<VideoUpdate>>)> {
        let path = path.canonicalize()?;
        if !path.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "el video debe ser un archivo",
            ));
        }
        let audio_command = has_audio(&path).then(|| media_command("IH_FFPLAY", "ffplay"));
        Self::start(&path, gain, audio_command, None, Duration::ZERO)
    }

    /// Decode a poster immediately and wait for Play. Preview never opens an audio stream.
    pub fn open_preview(
        path: &Path,
        control: PreviewControl,
    ) -> io::Result<(Self, watch::Receiver<Option<VideoUpdate>>)> {
        Self::open_preview_at(path, control, Duration::ZERO)
    }

    pub fn open_preview_at(
        path: &Path,
        control: PreviewControl,
        position: Duration,
    ) -> io::Result<(Self, watch::Receiver<Option<VideoUpdate>>)> {
        Self::start(
            &path.canonicalize()?,
            TrackGain::default(),
            None,
            Some(control.0),
            position,
        )
    }

    fn start(
        path: &Path,
        gain: TrackGain,
        audio_command: Option<Command>,
        preview_clock: Option<Arc<PreviewClock>>,
        position: Duration,
    ) -> io::Result<(Self, watch::Receiver<Option<VideoUpdate>>)> {
        let mut command = media_command("IH_FFMPEG", "ffmpeg");
        if preview_clock.is_none() {
            command.arg("-re");
        }
        command.args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "quiet",
            "-threads",
            "2",
            "-protocol_whitelist",
            "file,pipe",
        ]);
        if !position.is_zero() {
            command
                .arg("-ss")
                .arg(format!("{:.6}", position.as_secs_f64()));
        }
        command.arg("-i")
            .arg(path)
            .args(["-an", "-sn", "-dn", "-map", "0:v:0", "-vf",
                "scale=640:360:force_original_aspect_ratio=decrease,pad=640:360:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=24:start_time=0",
                "-threads", "1", "-pix_fmt", "bgra", "-f", "rawvideo", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        if audio_command.is_some() {
            // Both streams are paced by the same input demuxer. Pad an audio
            // stream that starts late instead of shifting it to the first frame.
            command
                .args([
                    "-map",
                    "0:a:0",
                    "-vn",
                    "-sn",
                    "-dn",
                    "-af",
                    "aresample=async=1:first_pts=0",
                    "-ac",
                    "2",
                    "-ar",
                    AUDIO_RATE,
                    "-f",
                    "s16le",
                    "pipe:2",
                ])
                .stderr(Stdio::piped());
        } else {
            command.stderr(Stdio::null());
        }
        let mut child = command.spawn().map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                io::Error::new(
                    error.kind(),
                    "No se encontró FFmpeg para reproducir el video. Instálalo o configura IH_FFMPEG.",
                )
            } else {
                error
            }
        })?;
        let audio = match child
            .stderr
            .take()
            .zip(audio_command)
            .map(|(input, command)| play_pcm(command, input, gain.clone()))
            .transpose()
        {
            Ok(audio) => audio,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let (mut playback, updates) = Self::start(path, gain, None, None, Duration::ZERO)?;
                playback.audio_warning = Some(format!(
                    "Video sin sonido: la salida de audio no se pudo iniciar ({error})"
                ));
                return Ok((playback, updates));
            }
        };
        Self::from_child(child, audio, preview_clock)
    }

    pub fn audio_warning(&self) -> Option<&str> {
        self.audio_warning.as_deref()
    }

    fn from_child(
        mut child: Child,
        audio: Option<AudioOutput>,
        preview_clock: Option<Arc<PreviewClock>>,
    ) -> io::Result<(Self, watch::Receiver<Option<VideoUpdate>>)> {
        let audio = audio.map(Arc::new);
        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            if let Some(audio) = &audio {
                audio.stop();
            }
            return Err(io::Error::other("FFmpeg no abrió la salida de video"));
        };
        let child = Arc::new(Mutex::new(child));
        let worker_child = child.clone();
        let worker_audio = audio.clone();
        let playback = Self {
            child,
            audio,
            audio_warning: None,
            preview_clock: preview_clock.clone(),
        };
        let (updates, receiver) = watch::channel(None);
        std::thread::Builder::new()
            .name("ih-video".into())
            .spawn(move || {
                let mut number = 0;
                loop {
                    let mut bytes = vec![0; FRAME_BYTES];
                    match stdout.read_exact(&mut bytes) {
                        Ok(()) => {
                            let pixels = bytes.into();
                            let update = if preview_clock.is_some() {
                                let update = VideoUpdate::PreviewFrame { pixels, number };
                                number += 1;
                                update
                            } else {
                                VideoUpdate::Frame(pixels)
                            };
                            if updates.send(Some(update)).is_err() {
                                stop(&worker_child);
                                return;
                            }
                            if preview_clock
                                .as_ref()
                                .is_some_and(|clock| !clock.next_frame())
                            {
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
                                Ok(status) if status.success() => {
                                    match worker_audio.as_deref().map(AudioOutput::wait).transpose()
                                    {
                                        Ok(Some(status)) if !status.success() => {
                                            VideoUpdate::AudioFailed(format!(
                                                "FFplay terminó con {status}"
                                            ))
                                        }
                                        Ok(_) => VideoUpdate::Finished,
                                        Err(error) => VideoUpdate::AudioFailed(error.to_string()),
                                    }
                                }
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

/// Duration of the selected video's timeline, when the container reports it.
pub fn video_duration(path: &Path) -> Option<Duration> {
    let output = media_command("IH_FFPROBE", "ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            "-i",
        ])
        .arg(path.canonicalize().ok()?)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let seconds = std::str::from_utf8(&output.stdout)
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()?;
    Duration::try_from_secs_f64(seconds)
        .ok()
        .filter(|duration| !duration.is_zero())
}

impl Drop for VideoPlayback {
    fn drop(&mut self) {
        if let Some(clock) = &self.preview_clock {
            clock.stop();
        }
        stop(&self.child);
        if let Some(audio) = &self.audio {
            audio.stop();
        }
    }
}

fn has_audio(path: &Path) -> bool {
    media_command("IH_FFPROBE", "ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=index",
            "-of",
            "csv=p=0",
            "-i",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|output| output.status.success() && !output.stdout.is_empty())
}

enum AudioOutput {
    Ffplay(Mutex<Child>),
    #[cfg(windows)]
    Native(windows_audio::NativeAudio),
}

impl AudioOutput {
    fn status(&self) -> io::Result<Option<std::process::ExitStatus>> {
        match self {
            Self::Ffplay(child) => child.lock().unwrap().try_wait(),
            #[cfg(windows)]
            Self::Native(native) => native.status(),
        }
    }

    fn wait(&self) -> io::Result<std::process::ExitStatus> {
        loop {
            if let Some(status) = self.status()? {
                return Ok(status);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn stop(&self) {
        match self {
            Self::Ffplay(child) => stop(child),
            #[cfg(windows)]
            Self::Native(native) => native.stop(),
        }
    }
}

fn play_pcm(
    mut command: Command,
    mut input: impl Read + Send + 'static,
    gain: TrackGain,
) -> io::Result<AudioOutput> {
    #[cfg(windows)]
    if command.get_program() == "ffplay"
        && std::env::var_os("IH_FFPLAY").is_none()
        && std::env::var_os("SDL_AUDIODRIVER").is_none()
        && let Ok((native, feed)) = windows_audio::NativeAudio::open(gain.clone())
    {
        feed.feed(input)?;
        return Ok(AudioOutput::Native(native));
    }
    let mut playback = command
        .args([
            "-nodisp",
            "-autoexit",
            "-hide_banner",
            "-loglevel",
            "error",
            "-probesize",
            "32",
            "-analyzeduration",
            "0",
            "-f",
            "wav",
            // FFplay buffers by packet count. Smaller WAV packets reduce the
            // amount of already-scaled audio queued after a fader change.
            "-max_size",
            "1024",
            "-protocol_whitelist",
            "pipe",
            "-i",
            "pipe:0",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let Some(output) = playback.stdin.take() else {
        let _ = playback.kill();
        let _ = playback.wait();
        return Err(io::Error::other("FFplay no abrió la entrada de audio"));
    };
    if let Err(error) = std::thread::Builder::new()
        .name("ih-audio".to_owned())
        .spawn(move || {
            if gain::stream(&mut input, output, &gain).is_err() {
                // Keep decoding video even if the audio player closes the pipe.
                let _ = io::copy(&mut input, &mut io::sink());
            }
        })
    {
        let _ = playback.kill();
        let _ = playback.wait();
        return Err(error);
    }
    Ok(AudioOutput::Ffplay(Mutex::new(playback)))
}

fn media_command(variable: &str, fallback: &str) -> Command {
    let command = Command::new(std::env::var_os(variable).unwrap_or_else(|| fallback.into()));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = command;
        command.creation_flags(0x0800_0000);
        command
    }
    #[cfg(not(windows))]
    command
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

/// Reproducción local de una pista independiente con FFmpeg y FFplay.
pub struct AudioPlayback {
    decoder: Child,
    player: AudioOutput,
}

impl AudioPlayback {
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::open_with_gain(path, TrackGain::default())
    }

    pub fn open_with_gain(path: &Path, gain: TrackGain) -> io::Result<Self> {
        let path = path.canonicalize()?;
        if !path.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "el audio debe ser un archivo",
            ));
        }
        let mut decoder = media_command("IH_FFMPEG", "ffmpeg")
            .args([
                "-nostdin",
                "-loglevel",
                "error",
                "-re",
                "-protocol_whitelist",
                "file,pipe",
                "-i",
            ])
            .arg(path)
            .args([
                "-map", "0:a:0", "-vn", "-sn", "-dn", "-ac", "2", "-ar", AUDIO_RATE, "-f", "s16le",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let player = decoder
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("FFmpeg no abrió la salida de audio"))
            .and_then(|input| play_pcm(media_command("IH_FFPLAY", "ffplay"), input, gain));
        match player {
            Ok(player) => Ok(Self { decoder, player }),
            Err(error) => {
                let _ = decoder.kill();
                let _ = decoder.wait();
                Err(error)
            }
        }
    }

    pub fn status(&mut self) -> io::Result<Option<std::process::ExitStatus>> {
        let decoder = self.decoder.try_wait()?;
        if decoder.is_some_and(|status| !status.success()) {
            return Ok(decoder);
        }
        let player = self.player.status()?;
        if player.is_some_and(|status| !status.success()) || decoder.is_some() {
            return Ok(player);
        }
        Ok(None)
    }
}

impl Drop for AudioPlayback {
    fn drop(&mut self) {
        let _ = self.decoder.kill();
        self.player.stop();
        let _ = self.decoder.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn playback_stops_if_decoder_closes_its_output_before_exiting() {
        let child = Command::new("sh")
            .args(["-c", "exec 1>&-; exec sleep 30"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (playback, _updates) = VideoPlayback::from_child(child, None, None).unwrap();
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(playback);
            done.send(()).unwrap();
        });
        finished.recv_timeout(Duration::from_secs(3)).unwrap();
    }
    #[test]
    #[ignore = "requires FFmpeg, FFprobe and FFplay with SDL_AUDIODRIVER=dummy"]
    fn video_and_audio_reach_their_consumers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clip de prueba ñ.mp4");
        let fixture = media_command("IH_FFMPEG", "ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=320x180:r=24:d=4",
                "-itsoffset",
                "0.4",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000:duration=3.6",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(fixture.success(), "FFmpeg fixture: {fixture}");
        let gain = TrackGain::default();
        gain.set(0.5);
        let (playback, mut updates) = VideoPlayback::open_with_gain(&path, gain.clone()).unwrap();
        let audio = playback
            .audio
            .as_ref()
            .expect("FFplay should receive the clip's audio");
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        let mut muted_at: Option<std::time::Instant> = None;
        let mut muted_frames = 0;
        loop {
            assert!(
                std::time::Instant::now() < deadline,
                "media playback timed out"
            );
            let peaks = gain.take_peaks();
            match muted_at {
                None if peaks.iter().any(|peak| *peak > 0.0) => {
                    assert!(peaks.iter().all(|peak| *peak <= 0.5));
                    gain.set(0.0);
                    muted_at = Some(std::time::Instant::now());
                }
                Some(at) if at.elapsed() >= Duration::from_millis(250) => {
                    assert_eq!(peaks, [0.0; 2], "track still has signal after mute");
                }
                _ => {}
            }
            if updates.has_changed().unwrap_or(true) {
                match updates
                    .borrow_and_update()
                    .as_ref()
                    .expect("decoder stopped")
                {
                    VideoUpdate::Frame(bytes) => {
                        assert_eq!(bytes.len(), FRAME_BYTES);
                        if muted_at.is_some_and(|at| at.elapsed() >= Duration::from_millis(250)) {
                            muted_frames += 1;
                        }
                    }
                    VideoUpdate::Finished => break,
                    VideoUpdate::PreviewFrame { .. } => panic!("unexpected preview frame"),
                    VideoUpdate::Failed(error) | VideoUpdate::AudioFailed(error) => {
                        panic!("{error}")
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        assert!(muted_at.is_some(), "no audio reached FFplay before mute");
        assert!(muted_frames > 0, "no video frames reached Rust after mute");
        assert!(audio.status().unwrap().unwrap().success());

        let missing_player = Command::new(dir.path().join("missing-ffplay.exe"));
        let (playback, mut updates) =
            VideoPlayback::start(&path, gain, Some(missing_player), None, Duration::ZERO).unwrap();
        assert!(playback.audio_warning().is_some());
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            assert!(
                std::time::Instant::now() < deadline,
                "no video without FFplay"
            );
            if updates.has_changed().unwrap_or(true) {
                match updates.borrow_and_update().as_ref() {
                    Some(VideoUpdate::Frame(bytes)) => {
                        assert_eq!(bytes.len(), FRAME_BYTES);
                        break;
                    }
                    update => panic!("expected frames without FFplay, got {update:?}"),
                }
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        drop(playback);

        let control = PreviewControl::default();
        let (preview, mut updates) = VideoPlayback::open_preview(&path, control.clone()).unwrap();
        assert!(preview.audio.is_none());
        let poster = wait_preview_frame(&mut updates);
        std::thread::sleep(Duration::from_millis(160));
        assert!(
            !updates.has_changed().unwrap(),
            "preview advanced while paused"
        );
        control.set_playing(true);
        wait_preview_frame(&mut updates);
        wait_preview_frame(&mut updates);
        control.set_playing(false);
        std::thread::sleep(Duration::from_millis(100));
        updates.borrow_and_update();
        std::thread::sleep(Duration::from_millis(160));
        assert!(
            !updates.has_changed().unwrap(),
            "preview continued after pause"
        );
        control.set_playing(true);
        wait_preview_frame(&mut updates);
        drop(preview);

        let duration = video_duration(&path).expect("fixture duration");
        assert!(duration >= Duration::from_secs(4));
        let (_seeked, mut seek_updates) = VideoPlayback::open_preview_at(
            &path,
            PreviewControl::default(),
            Duration::from_secs(2),
        )
        .unwrap();
        assert_ne!(
            poster,
            wait_preview_frame(&mut seek_updates),
            "seek returned the poster"
        );
    }

    fn wait_preview_frame(updates: &mut watch::Receiver<Option<VideoUpdate>>) -> Arc<[u8]> {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !updates.has_changed().expect("preview decoder stopped") {
            assert!(std::time::Instant::now() < deadline, "no preview frame");
            std::thread::sleep(Duration::from_millis(4));
        }
        let Some(VideoUpdate::PreviewFrame { pixels, .. }) =
            updates.borrow_and_update().as_ref().cloned()
        else {
            panic!("expected preview frame");
        };
        pixels
    }
}
