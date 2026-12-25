//! Detects active Windows media sessions (SMTC), metadata, artwork, and transport controls.
//! All WinRT calls run on a dedicated background thread so GPUI never blocks or deadlocks.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionMediaProperties,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
#[cfg(windows)]
use windows::Storage::Streams::DataReader;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowPlaying {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub artwork_path: Option<PathBuf>,
    pub duration_ms: u64,
    /// Position in the track when it was read, at `read_at`.
    pub position_ms: u64,
    pub read_at: Instant,
}

/// Readable name for the Windows app id of the player.
pub fn app_name(id: &str) -> String {
    let lower = id.to_lowercase();
    let known = [
        ("spotify", "Spotify"),
        ("msedge", "Edge"),
        ("chrome", "Chrome"),
        ("firefox", "Firefox"),
        ("308046b0af4a39cb", "Firefox"),
        ("zunemusic", "Media Player"),
        ("vlc", "VLC"),
    ];
    if let Some((_, name)) = known.iter().find(|(key, _)| lower.contains(key)) {
        return (*name).to_string();
    }
    match id.strip_suffix(".exe") {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => "System Media".to_string(),
    }
}

enum Command {
    Refresh,
    Toggle,
    Step(isize),
}

pub struct Player {
    pub current: Option<NowPlaying>,
    rx: Receiver<Option<NowPlaying>>,
    tx: Sender<Command>,
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    pub fn new() -> Self {
        let (state_tx, rx) = mpsc::channel();
        let (tx, cmd_rx) = mpsc::channel::<Command>();

        thread::Builder::new()
            .name("smtc-worker".into())
            .spawn(move || {
                #[cfg(windows)]
                smtc_worker_loop(state_tx, cmd_rx);

                #[cfg(not(windows))]
                {
                    let _ = (state_tx, cmd_rx);
                }
            })
            .ok();

        Self {
            current: None,
            rx,
            tx,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.current.as_ref().is_some_and(|c| c.playing)
    }

    /// Where the track is right now, counting on from the last reading.
    pub fn position_ms(&self) -> u64 {
        self.current.as_ref().map_or(0, |c| {
            let since = if c.playing {
                c.read_at.elapsed().as_millis() as u64
            } else {
                0
            };
            c.position_ms + since
        })
    }

    pub fn title(&self) -> String {
        match &self.current {
            Some(c) if !c.artist.is_empty() => format!("{} — {}", c.title, c.artist),
            Some(c) if !c.title.is_empty() => c.title.clone(),
            _ => "Nothing playing".to_string(),
        }
    }

    /// Non-blocking drain of the latest SMTC snapshot. Returns true if state changed.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        while let Ok(next) = self.rx.try_recv() {
            if next != self.current {
                self.current = next;
                changed = true;
            }
        }
        changed
    }

    pub fn refresh(&self) {
        let _ = self.tx.send(Command::Refresh);
    }

    pub fn toggle(&self) {
        let _ = self.tx.send(Command::Toggle);
    }

    pub fn step(&self, by: isize) {
        let _ = self.tx.send(Command::Step(by));
    }
}

#[cfg(windows)]
fn smtc_worker_loop(state_tx: Sender<Option<NowPlaying>>, cmd_rx: Receiver<Command>) {
    // Initialize MTA on this worker thread (ignore if already initialized).
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
    };

    let mut last_state: Option<NowPlaying> = None;
    let mut last_artwork: Option<PathBuf> = None;

    // Polls since the current track first appeared.
    let mut art_reads = 0u8;

    let mut poll_and_send = |last_state: &mut Option<NowPlaying>,
                             last_artwork: &mut Option<PathBuf>| {
        let next = poll_smtc(last_state.as_ref(), &mut art_reads);

        if let Some(new_art) = next.as_ref().and_then(|c| c.artwork_path.as_ref()) {
            if last_artwork.as_ref() != Some(new_art) {
                if let Some(old) = last_artwork.replace(new_art.clone()) {
                    let _ = std::fs::remove_file(old);
                }
            }
        } else if let Some(old) = last_artwork.take() {
            let _ = std::fs::remove_file(old);
        }

        if &next != last_state {
            *last_state = next.clone();
            let _ = state_tx.send(next);
        }
    };

    // Initial poll on startup.
    poll_and_send(&mut last_state, &mut last_artwork);

    loop {
        match cmd_rx.recv_timeout(Duration::from_millis(1000)) {
            Ok(Command::Refresh) => {
                poll_and_send(&mut last_state, &mut last_artwork);
            }
            Ok(Command::Toggle) => {
                if let Some(session) = current_session() {
                    // Windows decides play or pause from the real state.
                    let _ = session.TryTogglePlayPauseAsync().and_then(|op| op.get());
                }
                thread::sleep(Duration::from_millis(150));
                poll_and_send(&mut last_state, &mut last_artwork);
            }
            Ok(Command::Step(by)) => {
                if let Some(session) = current_session() {
                    let _ = if by >= 0 {
                        session.TrySkipNextAsync().and_then(|op| op.get())
                    } else {
                        session.TrySkipPreviousAsync().and_then(|op| op.get())
                    };
                }
                thread::sleep(Duration::from_millis(200));
                poll_and_send(&mut last_state, &mut last_artwork);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                poll_and_send(&mut last_state, &mut last_artwork);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(old) = last_artwork.take() {
                    let _ = std::fs::remove_file(old);
                }
                break;
            }
        }
    }
}

#[cfg(windows)]
fn current_session() -> Option<GlobalSystemMediaTransportControlsSession> {
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()?
        .get()
        .ok()?;
    manager.GetCurrentSession().ok()
}

#[cfg(windows)]
fn save_thumbnail(
    props: &GlobalSystemMediaTransportControlsSessionMediaProperties,
    track_key: &str,
    existing_path: Option<&PathBuf>,
) -> Option<PathBuf> {
    let stream_ref = props.Thumbnail().ok()?;
    let stream = stream_ref.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 16 * 1024 * 1024 {
        return None;
    }

    let reader = DataReader::CreateDataReader(&stream).ok()?;
    reader.LoadAsync(size as u32).ok()?.get().ok()?;

    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;

    let mut hasher = DefaultHasher::new();
    track_key.hash(&mut hasher);
    bytes.hash(&mut hasher);
    let digest = hasher.finish();

    let ext = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else if bytes.starts_with(b"RIFF") && bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        "webp"
    } else {
        "bin"
    };

    let path = std::env::temp_dir().join(format!("studyroom_cover_{digest:016x}.{ext}"));
    if existing_path == Some(&path) && path.exists() {
        return Some(path);
    }

    std::fs::write(&path, bytes).ok()?;
    Some(path)
}

#[cfg(windows)]
fn poll_smtc(previous: Option<&NowPlaying>, reads: &mut u8) -> Option<NowPlaying> {
    let session = current_session()?;
    let playback = session.GetPlaybackInfo().ok()?;
    let status = playback.PlaybackStatus().ok()?;
    let playing = status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;

    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title = props.Title().ok()?.to_string();
    let artist = props.Artist().ok()?.to_string();
    let app = session.SourceAppUserModelId().ok()?.to_string();

    if title.is_empty() && artist.is_empty() && !playing {
        return None;
    }

    let track_key = format!("{app}|{artist}|{title}");

    // Reuse the cover while the track is unchanged. Read it a few times
    // first, because some players deliver the art late.
    let same = previous.filter(|p| p.app == app && p.title == title && p.artist == artist);
    *reads = if same.is_some() {
        reads.saturating_add(1)
    } else {
        0
    };
    let old_art = same.and_then(|p| p.artwork_path.as_ref());
    let artwork_path = match old_art {
        Some(path) if *reads > 3 => Some(path.clone()),
        _ => save_thumbnail(&props, &track_key, old_art),
    };

    // Players report the position only now and then, so add the time since
    // their last report. Windows counts 100 ns ticks from the year 1601.
    let (mut position_ms, mut duration_ms) = (0, 0);
    if let Ok(timeline) = session.GetTimelineProperties() {
        let ms = |ticks: i64| ticks.max(0) as u64 / 10_000;
        duration_ms = timeline.EndTime().map_or(0, |t| ms(t.Duration));
        position_ms = timeline.Position().map_or(0, |t| ms(t.Duration));
        if playing {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| (d.as_nanos() / 100) as i64 + 116_444_736_000_000_000);
            let age = timeline
                .LastUpdatedTime()
                .map_or(0, |t| ms(now - t.UniversalTime));
            if age < duration_ms {
                position_ms = (position_ms + age).min(duration_ms);
            }
        }
    }

    Some(NowPlaying {
        duration_ms,
        position_ms,
        read_at: Instant::now(),
        app,
        title,
        artist,
        playing,
        artwork_path,
    })
}
