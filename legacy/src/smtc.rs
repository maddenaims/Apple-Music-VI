//! Apple Music desktop through Windows' media controls (SMTC): local, instant, no
//! network and no Apple Music account link needed. Covers play/pause/skip, the
//! current song, its progress and its cover.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;

/// Covers kept on disk; older ones are deleted.
const MAX_COVERS: usize = 100;
/// Apple Music's thumbnails are ~300x300 JPEGs; anything far bigger is not one.
const MAX_THUMB: u64 = 4 << 20;

pub struct Now {
    pub repeat: i32,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub progress_ms: i64,
    pub duration_ms: i64,
    pub shuffle: Option<bool>,
    /// Path relative to the scripts folder, "" when there is no cover.
    pub cover: String,
}

#[derive(Default)]
pub struct Smtc {
    mgr: Option<Manager>,
    song_key: String,
    cover: String,
}
pub fn matches_app(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    id.starts_with("appleinc.applemusic_")
        || id.starts_with("appleinc.applemusicwin_")
        || matches!(id.as_str(), "applemusic.exe" | "applemusic" | "apple music")
}
impl Smtc {
    fn session(&mut self) -> Option<Session> {
        if self.mgr.is_none() {
            self.mgr = Manager::RequestAsync().ok()?.join().ok();
        }
        let sessions = self.mgr.as_ref()?.GetSessions().ok()?;
        (0..sessions.Size().ok()?)
            .filter_map(|i| sessions.GetAt(i).ok())
            .find(|s| {
                s.SourceAppUserModelId()
                    .is_ok_and(|id| matches_app(&id.to_string()))
            })
    }
    pub fn repeat(&mut self) -> Option<bool> {
        use windows::Media::MediaPlaybackAutoRepeatMode as Mode;
        let s = self.session()?;
        let old = s
            .GetPlaybackInfo()
            .ok()?
            .AutoRepeatMode()
            .ok()?
            .Value()
            .ok()?;
        let next = if old == Mode::None {
            Mode::List
        } else if old == Mode::List {
            Mode::Track
        } else {
            Mode::None
        };
        s.TryChangeAutoRepeatModeAsync(next).ok()?.join().ok()
    }
    /// What Apple Music plays now; None when Apple Music is not running.
    pub fn now(&mut self) -> Option<Now> {
        let s = self.session()?;
        let info = s.GetPlaybackInfo().ok()?;
        let playing = info.PlaybackStatus().ok() == Some(Status::Playing);
        let shuffle = info.IsShuffleActive().ok().and_then(|r| r.Value().ok());
        let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let title = props.Title().map(|t| t.to_string()).unwrap_or_default();
        let artist = props.Artist().map(|t| t.to_string()).unwrap_or_default();
        let album = props
            .AlbumTitle()
            .map(|t| t.to_string())
            .unwrap_or_default();

        // Position is as of LastUpdatedTime; move it on to now while playing.
        let (mut progress_ms, mut duration_ms) = (0, 0);
        if let Ok(t) = s.GetTimelineProperties() {
            let pos = t.Position().map(|p| p.Duration).unwrap_or(0);
            let end = t.EndTime().map(|p| p.Duration).unwrap_or(0);
            let upd = t.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
            let ahead = if playing && upd > 0 {
                (filetime_now() - upd).max(0)
            } else {
                0
            };
            duration_ms = end / 10_000;
            progress_ms = ((pos + ahead) / 10_000).clamp(0, duration_ms.max(0));
        }

        // The cover only changes with the song: read Apple Music's thumbnail once per song.
        let key = format!("{title}\u{1}{artist}\u{1}{album}");
        if key != self.song_key {
            self.song_key = key;
            self.cover = save_cover(&props, &self.song_key).unwrap_or_default();
        }
        Some(Now {
            repeat: info
                .AutoRepeatMode()
                .ok()
                .and_then(|m| m.Value().ok())
                .map_or(0, |m| m.0),
            playing,
            title,
            artist,
            progress_ms,
            duration_ms,
            shuffle,
            cover: self.cover.clone(),
        })
    }

    /// Each returns None when Apple Music is not running, else whether Apple Music accepted.
    pub fn play(&mut self) -> Option<bool> {
        self.session()?.TryPlayAsync().ok()?.join().ok()
    }
    pub fn pause(&mut self) -> Option<bool> {
        self.session()?.TryPauseAsync().ok()?.join().ok()
    }
    pub fn next(&mut self) -> Option<bool> {
        self.session()?.TrySkipNextAsync().ok()?.join().ok()
    }
    pub fn prev(&mut self) -> Option<bool> {
        self.session()?.TrySkipPreviousAsync().ok()?.join().ok()
    }
    pub fn set_shuffle(&mut self, on: bool) -> Option<bool> {
        self.session()?
            .TryChangeShuffleActiveAsync(on)
            .ok()?
            .join()
            .ok()
    }
}

/// Windows FILETIME now (100 ns since 1601), the unit SMTC timestamps use.
fn filetime_now() -> i64 {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (d.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

/// Write the song's thumbnail under scripts/apple_phone/covers (VISE's
/// draw_image reads only there; it caches by path, hence one file per song).
fn save_cover(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
    key: &str,
) -> Option<String> {
    let rel = format!("apple_phone/covers/{:016x}.jpg", fnv(key));
    let path = crate::apple::scripts_dir().join(&rel);
    if path.exists() {
        return Some(rel);
    }
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_THUMB {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let n = reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut bytes = vec![0u8; n as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let dir = path.parent()?.to_path_buf();
    std::fs::create_dir_all(&dir).ok()?;
    // Write then rename: the game never reads half a file.
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &bytes).ok()?;
    std::fs::rename(&tmp, &path).ok()?;
    prune(&dir);
    Some(rel)
}

fn prune(dir: &PathBuf) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<_> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.retain(|(_, p)| {
        p.extension().is_some_and(|e| e == "jpg")
            && p.file_stem().is_some_and(|v| {
                v.len() == 16 && v.to_string_lossy().chars().all(|x| x.is_ascii_hexdigit())
            })
    });
    if files.len() <= MAX_COVERS {
        return;
    }
    files.sort();
    for (_, p) in &files[..files.len() - MAX_COVERS] {
        let _ = std::fs::remove_file(p);
    }
}

#[test]
fn app_ids() {
    assert!(matches_app("AppleInc.AppleMusic_win32abc!App"));
    assert!(matches_app("AppleMusic.exe"));
    assert!(matches_app("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"));
    for id in [
        "Spotify.exe",
        "AppleInc.AppleTV_xyz!App",
        "Chromium.3",
        "OtherAppleMusic.exe",
    ] {
        assert!(!matches_app(id));
    }
}
