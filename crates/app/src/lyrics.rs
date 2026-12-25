//! Lyrics from several free services, with per-word timing and
//! romanization. `fetch_all` blocks, so call it on a background thread.
//! Request details follow Mochy Desktop's providers.rs (GPL-3.0),
//! https://github.com/ryukeicii/Mochy-Desktop

use serde::Deserialize;
use serde_json::Value;

pub const PROVIDERS: [&str; 4] = ["Unison", "lrc.red", "YouLyPlus", "LrcLib"];

pub struct Word {
    pub start: u64,
    pub end: u64,
    pub text: String,
    /// Latin spelling, for words in other scripts.
    pub roman: Option<String>,
}

pub struct Line {
    pub start: u64,
    pub words: Vec<Word>,
}

pub enum Lyrics {
    /// The flag says whether the word timings are real, not estimated.
    Synced(Vec<Line>, bool),
    Plain(String),
    None,
}

impl Lyrics {
    /// What this result offers.
    pub fn kind(&self) -> &'static str {
        match self {
            Lyrics::Synced(_, true) => "Word",
            Lyrics::Synced(_, false) => "Line",
            Lyrics::Plain(_) => "Plain",
            Lyrics::None => "None",
        }
    }

    pub fn rank(&self) -> u8 {
        match self {
            Lyrics::Synced(_, true) => 3,
            Lyrics::Synced(_, false) => 2,
            Lyrics::Plain(_) => 1,
            Lyrics::None => 0,
        }
    }

    /// (line, word) being sung at `ms`. `None` before the first line.
    pub fn at(&self, ms: u64) -> Option<(usize, usize)> {
        let Lyrics::Synced(lines, _) = self else {
            return None;
        };
        let line = lines.iter().rposition(|l| l.start <= ms)?;
        let word = lines[line].words.iter().rposition(|w| w.start <= ms);
        Some((line, word.unwrap_or(0)))
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Record {
    duration: Option<f64>,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
    lyricsfile: Option<String>,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    lines: Vec<FileLine>,
}

#[derive(Deserialize)]
struct FileLine {
    #[serde(default)]
    text: String,
    start_ms: Option<u64>,
    end_ms: Option<u64>,
    words: Option<Vec<FileWord>>,
}

#[derive(Deserialize)]
struct FileWord {
    text: String,
    start_ms: u64,
    end_ms: Option<u64>,
}

struct Track {
    title: String,
    artist: String,
    seconds: u64,
}

/// Asks every provider at once. Results are in the order of `PROVIDERS`;
/// a provider that fails counts as having nothing.
pub fn fetch_all(title: &str, artist: &str, duration_ms: u64) -> Vec<Lyrics> {
    let track = Track {
        title: clean(title),
        artist: artist.trim_end_matches(" - Topic").trim().to_string(),
        seconds: duration_ms / 1000,
    };
    let providers: [fn(&Track) -> anyhow::Result<Lyrics>; 4] = [unison, lrc_red, youlyplus, lrclib];
    std::thread::scope(|scope| {
        let track = &track;
        let jobs: Vec<_> = providers
            .into_iter()
            .map(|provider| scope.spawn(move || provider(track)))
            .collect();
        jobs.into_iter()
            .zip(PROVIDERS)
            .map(|(job, name)| match job.join() {
                Ok(Ok(lyrics)) => lyrics,
                Ok(Err(e)) => {
                    eprintln!("lyrics from {name}: {e}");
                    Lyrics::None
                }
                Err(_) => Lyrics::None,
            })
            .collect()
    })
}

fn get(url: &str) -> ureq::Request {
    ureq::get(url)
        .timeout(std::time::Duration::from_secs(10))
        .set("User-Agent", "studyroom (flo study timer)")
}

/// A missing song (404) is `None`, not an error.
fn call(request: ureq::Request) -> anyhow::Result<Option<ureq::Response>> {
    match request.call() {
        Ok(response) => Ok(Some(response)),
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn unison(t: &Track) -> anyhow::Result<Lyrics> {
    let mut request = get("https://unison.betterlyrics.org/lyrics")
        .query("song", &t.title)
        .query("artist", &t.artist);
    if t.seconds > 0 {
        request = request.query("duration", &t.seconds.to_string());
    }
    let Some(response) = call(request)? else {
        return Ok(Lyrics::None);
    };
    let json: Value = response.into_json()?;
    let text = json["data"]["lyrics"].as_str().unwrap_or("").trim();
    Ok(if text.starts_with('<') {
        from_ttml(text)
    } else {
        from_text(text)
    })
}

fn lrc_red(t: &Track) -> anyhow::Result<Lyrics> {
    let request =
        get("https://lrc.red/search.json").query("q", &format!("{} {}", t.title, t.artist));
    let Some(response) = call(request)? else {
        return Ok(Lyrics::None);
    };
    let json: Value = response.into_json()?;
    // The same song: matching name and artist, and about the same length.
    let lower = |v: &Value| v.as_str().unwrap_or("").to_lowercase();
    let title = t.title.to_lowercase();
    let artist = t.artist.to_lowercase();
    let isrc = json["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|hit| {
            let name = lower(&hit["title"]);
            let by = lower(&hit["artist"]);
            let length = hit["duration"].as_f64().unwrap_or(0.0);
            let same = clean(&name) == title
                && !by.is_empty()
                && (artist.contains(&by) || by.contains(&artist))
                && (t.seconds == 0 || (length - t.seconds as f64).abs() <= 5.0);
            let isrc = hit["isrc"].as_str()?;
            // Only letters and digits may go into the address.
            (same && !isrc.is_empty() && isrc.chars().all(|c| c.is_ascii_alphanumeric()))
                .then(|| isrc.to_string())
        });
    let Some(isrc) = isrc else {
        return Ok(Lyrics::None);
    };
    Ok(
        match call(get(&format!("https://lrc.red/s/{isrc}.ttml")))? {
            Some(response) => from_ttml(&response.into_string()?),
            None => Lyrics::None,
        },
    )
}

fn youlyplus(t: &Track) -> anyhow::Result<Lyrics> {
    let mut failed = None;
    for server in [
        "https://lyricsplus.binimum.org",
        "https://lyricsplus.prjktla.my.id",
    ] {
        let mut request = get(&format!("{server}/v2/lyrics/get"))
            .query("title", &t.title)
            .query("artist", &t.artist);
        if t.seconds > 0 {
            request = request.query("duration", &t.seconds.to_string());
        }
        match call(request) {
            Ok(Some(response)) => {
                let lyrics = from_syllables(&response.into_json::<Value>()?);
                if lyrics.rank() > 0 {
                    return Ok(lyrics);
                }
            }
            Ok(None) => {}
            Err(e) => failed = Some(e),
        }
    }
    failed.map_or(Ok(Lyrics::None), Err)
}

fn lrclib(t: &Track) -> anyhow::Result<Lyrics> {
    let request = |url: &str| {
        get(url)
            .query("track_name", &t.title)
            .query("artist_name", &t.artist)
    };
    let mut exact = request("https://lrclib.net/api/get");
    if t.seconds > 0 {
        exact = exact.query("duration", &t.seconds.to_string());
    }
    let record = match call(exact)? {
        Some(response) => response.into_json::<Record>()?,
        None => {
            let found: Vec<Record> = request("https://lrclib.net/api/search")
                .call()?
                .into_json()?;
            // A very different length is another version of the song, so
            // its timings would be wrong.
            found
                .into_iter()
                .filter(|r| {
                    t.seconds == 0
                        || r.duration
                            .is_some_and(|d| (d - t.seconds as f64).abs() <= 5.0)
                })
                .min_by_key(|r| r.synced_lyrics.is_none())
                .unwrap_or_default()
        }
    };
    Ok(build(record))
}

/// LRC (with or without word stamps) or untimed text.
fn from_text(text: &str) -> Lyrics {
    let timed: Vec<(u64, &str)> = text.lines().filter_map(parse_lrc).collect();
    if timed.is_empty() {
        return if text.is_empty() {
            Lyrics::None
        } else {
            Lyrics::Plain(text.to_string())
        };
    }
    let mut real = false;
    let lines = timed
        .iter()
        .enumerate()
        .map(|(i, &(start, body))| {
            let end = timed.get(i + 1).map_or(start + 4000, |next| next.0);
            // "<00:01.00>one <00:01.50>two"
            let stamped: Vec<(u64, String)> = body
                .split('<')
                .filter_map(|part| {
                    let (time, word) = part.split_once('>')?;
                    Some((parse_time(time)?, word.to_string()))
                })
                .collect();
            let words = if stamped.is_empty() {
                estimate(if body.is_empty() { "♪" } else { body }, start, end)
            } else {
                real = true;
                let kana = has_kana(body);
                (0..stamped.len())
                    .filter(|&n| !stamped[n].1.trim().is_empty())
                    .map(|n| {
                        let until = stamped.get(n + 1).map_or(end, |next| next.0);
                        word(stamped[n].0, until, stamped[n].1.clone(), kana)
                    })
                    .collect()
            };
            Line { start, words }
        })
        .collect();
    Lyrics::Synced(lines, real)
}

/// Apple-style TTML: a `p` per line, a `span` per word or syllable.
fn from_ttml(text: &str) -> Lyrics {
    let Ok(document) = roxmltree::Document::parse(text) else {
        return Lyrics::None;
    };
    let mut real = false;
    let mut lines = Vec::new();
    for p in document
        .descendants()
        .filter(|n| n.tag_name().name() == "p")
    {
        let time = |node: roxmltree::Node, name: &str| node.attribute(name).and_then(parse_time);
        let Some(start) = time(p, "begin") else {
            continue;
        };
        let end = time(p, "end").unwrap_or(start + 4000);
        let kana = has_kana(&p.descendants().filter_map(|n| n.text()).collect::<String>());
        let mut words: Vec<Word> = Vec::new();
        for child in p.children() {
            if child.is_text() {
                // A space between two spans ends the word.
                let gap = child.text().unwrap_or("");
                if gap.starts_with(char::is_whitespace) {
                    if let Some(last) = words.last_mut() {
                        last.text.push(' ');
                    }
                }
                continue;
            }
            // Spans with a role are backing vocals or translations.
            if child.attributes().any(|a| a.name() == "role") {
                continue;
            }
            if let (Some(from), Some(until)) = (time(child, "begin"), time(child, "end")) {
                let inner: String = child.descendants().filter_map(|n| n.text()).collect();
                words.push(word(from, until, inner, kana));
            }
        }
        if words.is_empty() {
            let inner: String = p.descendants().filter_map(|n| n.text()).collect();
            words = estimate(inner.trim(), start, end);
        } else {
            real = true;
        }
        lines.push(Line { start, words });
    }
    if lines.is_empty() {
        Lyrics::None
    } else {
        Lyrics::Synced(lines, real)
    }
}

/// YouLyPlus: `lyrics[]` with `time`, `duration` and `syllabus[]`, in ms.
fn from_syllables(json: &Value) -> Lyrics {
    let number = |v: &Value| v.as_f64().unwrap_or(0.0).max(0.0) as u64;
    let mut real = false;
    let mut lines = Vec::new();
    for item in json["lyrics"].as_array().into_iter().flatten() {
        let start = number(&item["time"]);
        let text = item["text"].as_str().unwrap_or("");
        let parts: Vec<&Value> = item["syllabus"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| s["isBackground"].as_bool() != Some(true))
            .collect();
        let words = if parts.is_empty() {
            estimate(text, start, start + number(&item["duration"]).max(1000))
        } else {
            real = true;
            let kana = has_kana(text);
            // Some songs leave the spaces out of the syllables.
            let spaced = parts
                .iter()
                .any(|s| s["text"].as_str().is_some_and(|t| t.ends_with(' ')));
            parts
                .iter()
                .map(|s| {
                    let from = number(&s["time"]);
                    let mut text = s["text"].as_str().unwrap_or("").to_string();
                    if !spaced {
                        text.push(' ');
                    }
                    word(from, from + number(&s["duration"]), text, kana)
                })
                .collect()
        };
        lines.push(Line { start, words });
    }
    if lines.is_empty() {
        Lyrics::None
    } else {
        Lyrics::Synced(lines, real)
    }
}

/// "1:02.5", "00:01:02.500", "62.5" or "62.5s" to milliseconds.
fn parse_time(text: &str) -> Option<u64> {
    let mut seconds = 0.0;
    for part in text.trim().trim_end_matches('s').split(':') {
        seconds = seconds * 60.0 + part.parse::<f64>().ok()?;
    }
    Some((seconds * 1000.0).round() as u64)
}

/// Drops "(Official Video)", "[Lyrics]" and the like.
fn clean(title: &str) -> String {
    let cut = title.find(['(', '[', '【']).unwrap_or(title.len());
    let short = title[..cut].trim();
    if short.is_empty() {
        title.trim().to_string()
    } else {
        short.to_string()
    }
}

fn build(record: Record) -> Lyrics {
    let file = record
        .lyricsfile
        .as_deref()
        .and_then(|text| serde_yaml::from_str::<File>(text).ok());
    if let Some(file) = file {
        if file
            .lines
            .iter()
            .any(|l| l.words.as_ref().is_some_and(|w| !w.is_empty()))
        {
            let lines: Vec<Line> = file
                .lines
                .into_iter()
                .filter_map(|l| {
                    let start = l.start_ms?;
                    let kana = has_kana(&l.text);
                    let words = match l.words {
                        Some(words) if !words.is_empty() => {
                            // Without an end, a word lasts until the next one.
                            let last = l.end_ms.unwrap_or(start + 4000);
                            let ends: Vec<u64> = (0..words.len())
                                .map(|i| {
                                    words[i].end_ms.unwrap_or_else(|| {
                                        words.get(i + 1).map_or(last, |w| w.start_ms)
                                    })
                                })
                                .collect();
                            words
                                .into_iter()
                                .zip(ends)
                                .map(|(w, end)| word(w.start_ms, end, w.text, kana))
                                .collect()
                        }
                        _ => estimate(&l.text, start, l.end_ms.unwrap_or(start + 4000)),
                    };
                    Some(Line { start, words })
                })
                .collect();
            return Lyrics::Synced(lines, true);
        }
    }

    if let Some(lrc) = record.synced_lyrics.as_deref() {
        let timed: Vec<(u64, &str)> = lrc.lines().filter_map(parse_lrc).collect();
        if !timed.is_empty() {
            let lines = timed
                .iter()
                .enumerate()
                .map(|(i, &(start, text))| {
                    let end = timed.get(i + 1).map_or(start + 4000, |next| next.0);
                    let text = if text.is_empty() { "♪" } else { text };
                    Line {
                        start,
                        words: estimate(text, start, end),
                    }
                })
                .collect();
            return Lyrics::Synced(lines, false);
        }
    }

    match record.plain_lyrics {
        Some(text) if !text.trim().is_empty() => Lyrics::Plain(text),
        _ => Lyrics::None,
    }
}

/// "[01:23.45] text" to (milliseconds, text).
fn parse_lrc(line: &str) -> Option<(u64, &str)> {
    let (time, text) = line.strip_prefix('[')?.split_once(']')?;
    let (minutes, seconds) = time.split_once(':')?;
    let minutes: u64 = minutes.parse().ok()?;
    let seconds: f64 = seconds.parse().ok()?;
    Some((minutes * 60_000 + (seconds * 1000.0) as u64, text.trim()))
}

/// Guesses word timings by sharing the line's time out by word length.
fn estimate(text: &str, start: u64, end: u64) -> Vec<Word> {
    let mut parts: Vec<String> = Vec::new();
    let mut open = false;
    for c in text.chars() {
        if "ゃゅょぁぃぅぇぉャュョァィゥェォー".contains(c) && !parts.is_empty() {
            parts.last_mut().unwrap().push(c);
        } else if is_cjk(c) {
            // No spaces in these scripts: one character at a time.
            parts.push(c.to_string());
            open = false;
        } else {
            if !open {
                parts.push(String::new());
            }
            parts.last_mut().unwrap().push(c);
            open = !c.is_whitespace();
        }
    }
    let total: usize = parts.iter().map(|p| p.chars().count()).sum();
    // A long gap after a line is usually instrumental, not slow singing.
    let length = end.saturating_sub(start).min(total as u64 * 400);
    let kana = has_kana(text);
    let mut before = 0;
    parts
        .into_iter()
        .map(|part| {
            let at = start + length * before as u64 / total.max(1) as u64;
            before += part.chars().count();
            let end = start + length * before as u64 / total.max(1) as u64;
            word(at, end, part, kana)
        })
        .collect()
}

fn word(start: u64, end: u64, text: String, japanese: bool) -> Word {
    // Kanji would come out with their Chinese reading, so leave them alone.
    let kanji = japanese && text.chars().any(is_han);
    let foreign = text.chars().any(|c| c.is_alphabetic() && c as u32 > 0x24F);
    let roman = (foreign && !kanji).then(|| any_ascii::any_ascii(text.trim()).to_lowercase());
    Word {
        start,
        end,
        text,
        roman,
    }
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9FFF}')
}

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30FF}')
}

fn is_cjk(c: char) -> bool {
    is_han(c) || is_kana(c)
}

fn has_kana(text: &str) -> bool {
    text.chars().any(is_kana)
}
