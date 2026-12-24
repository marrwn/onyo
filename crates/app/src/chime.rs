//! A soft two-note chime, generated in code (no audio file needed).

use std::time::Duration;

use rodio::source::SineWave;
use rodio::{OutputStream, Sink, Source};

pub fn play() {
    // Its own thread: the audio stream must stay alive while the sound plays.
    std::thread::spawn(|| {
        let Ok((_stream, handle)) = OutputStream::try_default() else {
            return;
        };
        let Ok(sink) = Sink::try_new(&handle) else {
            return;
        };
        for frequency in [660.0, 880.0] {
            sink.append(
                SineWave::new(frequency)
                    .take_duration(Duration::from_millis(260))
                    .amplify(0.15)
                    .fade_in(Duration::from_millis(30)),
            );
        }
        sink.sleep_until_end();
    });
}
