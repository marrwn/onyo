//! The end-of-phase chime, generated as a small WAV file.
//!
//! Generating it means the app ships no audio asset: no binary blob, no
//! licence question, and it stays a pure function we can test. The app writes
//! these bytes to a temp file and hands the path to the OS player.

/// 44.1 kHz, mono, 16-bit PCM: playable everywhere without decoding.
pub const SAMPLE_RATE: u32 = 44_100;

/// Two soft bell notes: A5 then E6, each decaying away.
const NOTES: [(f32, f32); 2] = [(880.0, 0.00), (1318.51, 0.16)];

/// Total length of the chime in seconds.
pub const DURATION_SECS: f32 = 0.60;

/// A complete WAV file as bytes.
pub fn chime_wav() -> Vec<u8> {
    let samples = render(SAMPLE_RATE);
    encode_wav(&samples, SAMPLE_RATE)
}

/// The raw mono samples, in [-1, 1].
pub fn render(sample_rate: u32) -> Vec<f32> {
    let rate = sample_rate as f32;
    let total = (DURATION_SECS * rate) as usize;
    let mut out = Vec::with_capacity(total);
    for index in 0..total {
        let t = index as f32 / rate;
        let mut value = 0.0;
        for (frequency, start) in NOTES {
            let local = t - start;
            if local < 0.0 {
                continue;
            }
            // Short fade-in so the note does not click, then an exponential
            // decay so it rings out like a bell instead of stopping dead.
            let attack = (local / 0.006).min(1.0);
            let decay = (-4.5 * local).exp();
            let envelope = attack * decay;
            let wave = (local * frequency * std::f32::consts::TAU).sin()
                + 0.28 * (local * frequency * 2.0 * std::f32::consts::TAU).sin();
            value += 0.22 * envelope * wave;
        }
        out.push(value.clamp(-1.0, 1.0));
    }
    out
}

/// Little-endian 16-bit PCM in a RIFF/WAVE container.
pub fn encode_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let bits = 16u16;
    let channels = 1u16;
    let block_align = channels * bits / 8;
    let byte_rate = sample_rate * u32::from(block_align);
    let data_len = (samples.len() * 2) as u32;

    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * 32_767.0) as i16;
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32_at(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    fn u16_at(bytes: &[u8], offset: usize) -> u16 {
        u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
    }

    #[test]
    fn wav_header_describes_the_payload() {
        let wav = chime_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u32_at(&wav, 16), 16);
        assert_eq!(u16_at(&wav, 20), 1); // PCM
        assert_eq!(u16_at(&wav, 22), 1); // mono
        assert_eq!(u32_at(&wav, 24), SAMPLE_RATE);
        assert_eq!(u32_at(&wav, 28), SAMPLE_RATE * 2); // byte rate
        assert_eq!(u16_at(&wav, 34), 16); // bits
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32_at(&wav, 4) as usize, wav.len() - 8);
        assert_eq!(u32_at(&wav, 40) as usize, wav.len() - 44);
    }

    #[test]
    fn the_chime_is_audible_and_fits_in_a_second() {
        let wav = chime_wav();
        let data = &wav[44..];
        let peak = data
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]).abs())
            .max()
            .unwrap();
        assert!(peak > 3000, "peak was {peak}");
        assert!(peak <= 32_767);
        let seconds = (data.len() / 2) as f32 / SAMPLE_RATE as f32;
        assert!((seconds - DURATION_SECS).abs() < 0.01, "was {seconds}s");
    }

    #[test]
    fn it_starts_quiet_and_ends_quiet() {
        let samples = render(SAMPLE_RATE);
        assert!(samples[0].abs() < 0.01);
        assert!(samples[samples.len() - 1].abs() < 0.05);
        assert!(samples.iter().all(|s| s.abs() <= 1.0));
    }
}
