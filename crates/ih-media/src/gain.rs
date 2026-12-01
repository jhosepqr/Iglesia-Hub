use std::{
    io::{self, Read, Write},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

#[derive(Clone)]
pub struct TrackGain(Arc<AtomicU32>);

impl Default for TrackGain {
    fn default() -> Self {
        Self(Arc::new(AtomicU32::new(1.0_f32.to_bits())))
    }
}

impl TrackGain {
    pub fn set(&self, gain: f32) {
        let gain = if gain.is_finite() {
            gain.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.0.store(gain.to_bits(), Ordering::Relaxed);
    }

    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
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
    loop {
        let size = pcm.read(&mut buffer[pending..])?;
        if size == 0 {
            return Ok(());
        }
        let end = pending + size;
        let paired = end & !1;
        let gain = gain.get();
        let (samples, _) = buffer[..paired].as_chunks_mut::<2>();
        for sample in samples {
            let value = i16::from_le_bytes(*sample);
            *sample = ((f32::from(value) * gain).round() as i16).to_le_bytes();
        }
        output.write_all(&buffer[..paired])?;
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
        let pcm = [0x00, 0x40, 0x00, 0xc0];
        let mut output = Vec::new();
        gain.set(0.5);
        stream(pcm.as_slice(), &mut output, &gain).unwrap();
        assert_eq!(&output[44..], &[0x00, 0x20, 0x00, 0xe0]);
        gain.set(0.0);
        output.clear();
        stream(pcm.as_slice(), &mut output, &gain).unwrap();
        assert_eq!(&output[44..], &[0; 4]);
    }
}
