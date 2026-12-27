//! A soft chime, generated in code (no audio file needed).

use std::time::Duration;

use rodio::source::SineWave;
use rodio::{OutputStream, Sink, Source};
use studyroom_core::AlertSound;

pub fn play_sound(sound: AlertSound, volume: u8) {
    let vol = (volume as f32 / 100.0).clamp(0.0, 1.0);
    if sound == AlertSound::None || vol < 0.01 {
        return;
    }
    let freqs: Vec<f32> = match sound {
        AlertSound::Sparkle => vec![660.0, 880.0],
        AlertSound::Chime => vec![523.25, 659.25, 783.99],
        AlertSound::Bell => vec![880.0],
        AlertSound::None => return,
    };
    std::thread::spawn(move || {
        let Ok((_stream, handle)) = OutputStream::try_default() else {
            return;
        };
        let Ok(sink) = Sink::try_new(&handle) else {
            return;
        };
        for frequency in freqs {
            sink.append(
                SineWave::new(frequency)
                    .take_duration(Duration::from_millis(260))
                    .amplify(0.15 * vol)
                    .fade_in(Duration::from_millis(30)),
            );
        }
        sink.sleep_until_end();
    });
}
