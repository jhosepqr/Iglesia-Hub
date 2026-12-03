use std::{
    io::{self, Read},
    os::windows::process::ExitStatusExt,
    process::ExitStatus,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread,
    time::Duration,
};

use cpal::{
    SampleFormat, SampleRate, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::TrackGain;

const SAMPLE_RATE: SampleRate = SampleRate(48_000);
const SAMPLES: usize = 480;
const QUEUE_BLOCKS: usize = 16;

struct Block {
    samples: [i16; SAMPLES],
    len: usize,
}

#[derive(Default)]
struct State {
    stop: AtomicBool,
    drained: AtomicBool,
    primed: AtomicBool,
    result: Mutex<Option<Result<(), String>>>,
}

pub(crate) struct NativeAudio(Arc<State>);

pub(crate) struct PcmInput {
    sender: SyncSender<Block>,
    state: Arc<State>,
}

impl NativeAudio {
    /// Start the device before taking ownership of the decoder pipe so the
    /// caller can fall back to FFplay if the device cannot be opened.
    pub(crate) fn open(gain: TrackGain) -> io::Result<(Self, PcmInput)> {
        let state = Arc::new(State::default());
        let thread_state = state.clone();
        let (input, pcm) = mpsc::sync_channel(QUEUE_BLOCKS);
        let (ready, result) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("ih-audio-device".into())
            .spawn(move || {
                let stream = match device_stream(pcm, gain, thread_state.clone()) {
                    Ok(stream) => stream,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return;
                    }
                };
                if ready.send(Ok(())).is_err() {
                    return;
                }
                while !thread_state.stop.load(Ordering::Relaxed)
                    && !thread_state.drained.load(Ordering::Relaxed)
                    && thread_state.result.lock().unwrap().is_none()
                {
                    thread::sleep(Duration::from_millis(10));
                }
                if thread_state.drained.load(Ordering::Relaxed) {
                    // Let the device play the last buffer submitted by the callback.
                    thread::sleep(Duration::from_millis(50));
                }
                drop(stream);
                thread_state.result.lock().unwrap().get_or_insert(Ok(()));
            })?;
        result
            .recv_timeout(Duration::from_secs(2))
            .map_err(io::Error::other)??;
        Ok((
            Self(state.clone()),
            PcmInput {
                sender: input,
                state,
            },
        ))
    }

    pub(crate) fn status(&self) -> io::Result<Option<ExitStatus>> {
        match &*self.0.result.lock().unwrap() {
            None => Ok(None),
            Some(Ok(())) => Ok(Some(ExitStatus::from_raw(0))),
            Some(Err(error)) => Err(io::Error::other(error.clone())),
        }
    }

    pub(crate) fn stop(&self) {
        self.0.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for NativeAudio {
    fn drop(&mut self) {
        self.stop();
    }
}

impl PcmInput {
    pub(crate) fn feed(self, mut source: impl Read + Send + 'static) -> io::Result<()> {
        thread::Builder::new()
            .name("ih-audio-input".into())
            .spawn(move || {
                let mut bytes = [0; SAMPLES * 2];
                let mut blocks = 0;
                loop {
                    let mut count = 0;
                    while count < bytes.len() {
                        match source.read(&mut bytes[count..]) {
                            Ok(0) => break,
                            Ok(read) => count += read,
                            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                            Err(_) => break,
                        }
                    }
                    if count < 4 {
                        self.state.primed.store(true, Ordering::Relaxed);
                        return;
                    }
                    let mut block = Block {
                        samples: [0; SAMPLES],
                        len: (count / 4) * 2,
                    };
                    let (pairs, _) = bytes[..count].as_chunks::<2>();
                    for (sample, pair) in block.samples.iter_mut().zip(pairs) {
                        *sample = i16::from_le_bytes(*pair);
                    }
                    if self.sender.send(block).is_err() {
                        // FFmpeg may have video on another pipe.
                        let _ = io::copy(&mut source, &mut io::sink());
                        return;
                    }
                    blocks += 1;
                    if blocks == 4 {
                        self.state.primed.store(true, Ordering::Relaxed);
                    }
                }
            })?;
        Ok(())
    }
}

fn device_stream(pcm: Receiver<Block>, gain: TrackGain, state: Arc<State>) -> io::Result<Stream> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or_else(|| io::Error::other("No hay dispositivo de audio predeterminado"))?;
    let config = device
        .supported_output_configs()
        .map_err(io::Error::other)?
        .filter(|config| {
            config.channels() == 2
                && config.min_sample_rate() <= SAMPLE_RATE
                && config.max_sample_rate() >= SAMPLE_RATE
        })
        .find(|config| {
            matches!(
                config.sample_format(),
                SampleFormat::F32 | SampleFormat::I16
            )
        })
        .ok_or_else(|| io::Error::other("El dispositivo no admite audio estéreo a 48 kHz"))?
        .with_sample_rate(SAMPLE_RATE);
    let stream = match config.sample_format() {
        SampleFormat::F32 => build_stream(&device, &config.config(), pcm, gain, state, |value| {
            value / 32_768.0
        })?,
        _ => build_stream(&device, &config.config(), pcm, gain, state, |value| {
            value.round() as i16
        })?,
    };
    stream.play().map_err(io::Error::other)?;
    Ok(stream)
}

fn build_stream<T: SizedSample>(
    device: &cpal::Device,
    config: &StreamConfig,
    pcm: Receiver<Block>,
    gain: TrackGain,
    state: Arc<State>,
    convert: impl Fn(f32) -> T + Send + 'static,
) -> io::Result<Stream> {
    let mut callback = AudioCallback::new(pcm, gain, state.clone());
    device
        .build_output_stream(
            config,
            move |output: &mut [T], _| callback.fill(output, &convert),
            move |error| {
                *state.result.lock().unwrap() = Some(Err(error.to_string()));
            },
            None,
        )
        .map_err(io::Error::other)
}

struct AudioCallback {
    pcm: Receiver<Block>,
    block: Block,
    cursor: usize,
    gain: TrackGain,
    state: Arc<State>,
}

impl AudioCallback {
    fn new(pcm: Receiver<Block>, gain: TrackGain, state: Arc<State>) -> Self {
        Self {
            pcm,
            gain,
            state,
            block: Block {
                samples: [0; SAMPLES],
                len: 0,
            },
            cursor: 0,
        }
    }

    fn fill<T>(&mut self, output: &mut [T], convert: impl Fn(f32) -> T) {
        if self.state.stop.load(Ordering::Relaxed) || !self.state.primed.load(Ordering::Relaxed) {
            output.fill_with(|| convert(0.0));
            return;
        }
        let level = self.gain.get();
        let mut peaks = [0; 2];
        for (index, sample) in output.iter_mut().enumerate() {
            let value = f32::from(self.sample()) * level;
            *sample = convert(value);
            peaks[index % 2] = peaks[index % 2].max((value.round() as i16).unsigned_abs());
        }
        self.gain.record_peaks(peaks);
    }

    fn sample(&mut self) -> i16 {
        if self.cursor == self.block.len {
            match self.pcm.try_recv() {
                Ok(next) => {
                    self.block = next;
                    self.cursor = 0;
                }
                Err(TryRecvError::Empty) => return 0,
                Err(TryRecvError::Disconnected) => {
                    self.state.drained.store(true, Ordering::Relaxed);
                    return 0;
                }
            }
        }
        let value = self.block.samples[self.cursor];
        self.cursor += 1;
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_changes_apply_to_samples_already_in_the_device_queue() {
        let state = Arc::new(State::default());
        state.primed.store(true, Ordering::Relaxed);
        let (input, pcm) = mpsc::sync_channel(1);
        input
            .send(Block {
                samples: [4000; SAMPLES],
                len: SAMPLES,
            })
            .unwrap();
        let gain = TrackGain::default();
        let mut callback = AudioCallback::new(pcm, gain.clone(), state);
        let mut output = [0; 4];
        callback.fill(&mut output, |sample| sample as i16);
        assert_eq!(output, [4000; 4]);
        assert!(gain.take_peaks().iter().all(|peak| *peak > 0.0));
        gain.set(0.25);
        callback.fill(&mut output, |sample| sample as i16);
        assert_eq!(output, [1000; 4]);
        gain.set(0.0);
        callback.fill(&mut output, |sample| sample as i16);
        assert_eq!(output, [0; 4]);
    }
}
