use std::{
    io::{self, Read, Write},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

#[derive(Clone)]
pub struct TrackGain(Arc<TrackLevel>);

struct TrackLevel {
    gain: AtomicU32,
    peaks: AtomicU32,
}

impl Default for TrackGain {
    fn default() -> Self {
        Self(Arc::new(TrackLevel {
            gain: AtomicU32::new(1.0_f32.to_bits()),
            peaks: AtomicU32::new(0),
        }))
    }
}

impl TrackGain {
    pub fn set(&self, gain: f32) {
        let gain = if gain.is_finite() {
            gain.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.0.gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    pub(crate) fn get(&self) -> f32 {
        f32::from_bits(self.0.gain.load(Ordering::Relaxed))
    }

    /// Post-fader stereo peaks since the previous read, normalized to 0–1.
    pub fn take_peaks(&self) -> [f32; 2] {
        peak_channels(self.0.peaks.swap(0, Ordering::Relaxed)).map(|peak| f32::from(peak) / 32768.0)
    }

    pub(crate) fn record_peaks(&self, peaks: [u16; 2]) {
        let _ = self
            .0
            .peaks
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |old| {
                let [left, right] = peak_channels(old);
                Some((u32::from(left.max(peaks[0])) << 16) | u32::from(right.max(peaks[1])))
            });
    }
}

fn peak_channels(packed: u32) -> [u16; 2] {
    [(packed >> 16) as u16, packed as u16]
}

pub(crate) fn stream(
    mut pcm: impl Read,
    mut output: impl Write,
    gain: &TrackGain,
) -> io::Result<()> {
    // Streaming PCM WAV: 48 kHz, stereo, signed 16-bit samples, unknown length.
    output.write_all(b"RIFF\xff\xff\xff\xffWAVEfmt \x10\0\0\0\x01\0\x02\0\x80\xbb\0\0\0\xee\x02\0\x04\0\x10\0data\xff\xff\xff\xff")?;
    let mut buffer = [0; 2048];
    let mut pending = 0;
    let mut channel = 0;
    loop {
        let size = pcm.read(&mut buffer[pending..])?;
        if size == 0 {
            return Ok(());
        }
        let end = pending + size;
        let paired = end & !1;
        let level = gain.get();
        let mut peaks = [0; 2];
        let (samples, _) = buffer[..paired].as_chunks_mut::<2>();
        for sample in samples {
            let value = (f32::from(i16::from_le_bytes(*sample)) * level).round() as i16;
            *sample = value.to_le_bytes();
            peaks[channel] = peaks[channel].max(value.unsigned_abs());
            channel ^= 1;
        }
        output.write_all(&buffer[..paired])?;
        gain.record_peaks(peaks);
        pending = end - paired;
        if pending != 0 {
            buffer[0] = buffer[paired];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_gain_and_mute_to_pcm() {
        let gain = TrackGain::default();
        let pcm = [0x00, 0x40, 0x00, 0x80];
        let mut output = Vec::new();
        gain.set(0.5);
        stream(pcm.as_slice(), &mut output, &gain).unwrap();
        assert_eq!(&output[44..], &[0x00, 0x20, 0x00, 0xc0]);
        assert_eq!(gain.take_peaks(), [0.25, 0.5]);
        assert_eq!(gain.take_peaks(), [0.0; 2]);
        gain.set(0.0);
        output.clear();
        stream(pcm.as_slice(), &mut output, &gain).unwrap();
        assert_eq!(&output[44..], &[0; 4]);
        assert_eq!(gain.take_peaks(), [0.0; 2]);
    }
}
