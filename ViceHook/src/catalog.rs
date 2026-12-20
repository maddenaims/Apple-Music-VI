use crate::emit;
use serde_json::{json, Value};
use std::{env, fs, time::Duration};

pub fn encode(q: &str) -> String {
    q.bytes()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                char::from(c).to_string()
            } else {
                format!("%{c:02X}")
            }
        })
        .collect()
}
pub fn handle(cmd: &str, v: &Value) -> Result<(), &'static str> {
    let q = v["q"].as_str().unwrap_or("");
    let uri = v["uri"].as_str().unwrap_or("");
    if cmd == "sync" {
        crate::lists::sync();
        return Ok(());
    }
    if cmd == "list" && !matches!(q, "local" | "playlists" | "playlists!") {
        if q.starts_with("playlist") && (uri.len() != 64 || !uri.bytes().all(|b| b.is_ascii_hexdigit())) {
            return Err("Open the playlists again");
        }
        crate::lists::load(q, uri);
        return Ok(());
    }
    if cmd == "list" && q == "local" {
        let file = crate::apple::scripts_dir().join("songs.tsv");
        if std::fs::metadata(&file).map_or(true, |m| m.len() > 4_000_000) {
            return Err("Add songs.tsv to AppleMusicVI");
        }
        let text = std::fs::read_to_string(file).map_err(|_| "Use a UTF-8 song list")?;
        let rows:Vec<_>=text.trim_start_matches('\u{feff}').lines().filter_map(|row|{
           let (title,artist)=row.split_once('\t')?;
           if title.trim().is_empty() || title=="Name"||title=="Title"{return None}
           Some(json!({"name":title.chars().take(120).collect::<String>(),"sub":artist.split('\t').next().unwrap_or("").chars().take(120).collect::<String>(),"uri":""}))
        }).take(1000).collect();
        emit(
            "apple:list",
            &json!({"kind":"local","items":rows}).to_string(),
        );
        return Ok(());
    }
    let dir =
        std::path::PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("Local profile unavailable")?)
            .join("AppleMusicVI");
    let read = |name: &str| {
        fs::read_to_string(dir.join(name))
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let mut region = read("storefront.txt").to_ascii_lowercase();
    if region.is_empty() {
        region = "us".into()
    }
    if region.len() != 2 || !region.bytes().all(|c| c.is_ascii_lowercase()) {
        return Err("Check storefront.txt");
    }
    if cmd == "art" {
        crate::covers::ask(&region, q);
        return Ok(());
    }
    if cmd == "album" || cmd == "artist" {
        let mut items = lookup_tracks(&region, q, cmd)?;
        crate::covers::attach(&mut items);
        emit(
            "apple:list",
            &json!({"kind":"catalog","id":q,"items":items}).to_string(),
        );
        return Ok(());
    }
    if cmd != "search" {
        return desktop(cmd, q, uri);
    }
    let term = v["q"].as_str().unwrap_or("").trim();
    if term.is_empty() || term.len() > 160 {
        return Err("Enter a song, album, or artist");
    }
    let filter = match uri {
        "songs" | "albums" | "artists" => uri,
        _ => "top",
    };
    let mut items = search(&region, term, filter)?;
    crate::covers::attach(&mut items);
    emit(
        "apple:list",
        &json!({"kind":"search","id":format!("{term}\u{001f}{filter}"),"items":items}).to_string(),
    );
    Ok(())
}
fn itunes_get(url: &str) -> Result<Value, &'static str> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(9)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .get(url)
        .call()
        .map_err(|_| "Apple search connection failed")?;
    match response.status().as_u16() {
        200 => (),
        429 => return Err("Too many searches. Try later"),
        _ => return Err("Apple search unavailable"),
    }
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|_| "Could not read catalog")?;
    serde_json::from_str(&body).map_err(|_| "Invalid catalog response")
}
fn parse_song(r: &Value) -> Option<Value> {
    let title = r["trackName"].as_str()?;
    let artist = r["artistName"].as_str()?;
    let album = r["collectionId"].as_u64().unwrap_or(0);
    let song = r["trackId"].as_u64()?;
    let ms = r["trackTimeMillis"].as_u64().unwrap_or(0);
    let time = if ms > 0 {
        format!("{}:{:02}", ms / 60000, (ms / 1000) % 60)
    } else {
        String::new()
    };
    Some(json!({
        "name": title,
        "sub": artist,
        "time": time,
        "uri": format!("{album}/{song}"),
        "pic": r["artworkUrl100"].as_str().unwrap_or(""),
        "kind": "song"
    }))
}
fn parse_album(r: &Value, tag_prefix: bool) -> Option<Value> {
    let title = r["collectionName"].as_str()?;
    let artist = r["artistName"].as_str()?;
    let album = r["collectionId"].as_u64()?;
    let sub = if tag_prefix {
        format!("Album · {artist}")
    } else {
        artist.to_string()
    };
    Some(json!({
        "name": title,
        "sub": sub,
        "uri": album.to_string(),
        "pic": r["artworkUrl100"].as_str().unwrap_or(""),
        "kind": "album"
    }))
}
fn parse_artist(r: &Value, tag_prefix: bool) -> Option<Value> {
    let name = r["artistName"].as_str()?;
    let id = r["artistId"].as_u64()?;
    let genre = r["primaryGenreName"].as_str().unwrap_or("Music");
    let sub = if tag_prefix {
        format!("Artist · {genre}")
    } else {
        genre.to_string()
    };
    Some(json!({
        "name": name,
        "sub": sub,
        "uri": id.to_string(),
        "pic": "",
        "kind": "artist"
    }))
}
fn search(region: &str, term: &str, filter: &str) -> Result<Vec<Value>, &'static str> {
    let entity = match filter {
        "songs" => "song",
        "albums" => "album",
        "artists" => "musicArtist",
        _ => "musicArtist,album,song",
    };
    let limit = if filter == "songs" { 25 } else { 20 };
    let url = format!(
        "https://itunes.apple.com/search?country={region}&media=music&entity={entity}&limit={limit}&term={}",
        encode(term)
    );
    let j = itunes_get(&url)?;
    let results = j["results"].as_array().into_iter().flatten();
    if filter == "songs" {
        return Ok(results.filter_map(parse_song).take(25).collect());
    }
    if filter == "albums" {
        return Ok(results.filter_map(|r| parse_album(r, false)).take(20).collect());
    }
    if filter == "artists" {
        return Ok(results.filter_map(|r| parse_artist(r, false)).take(20).collect());
    }
    let mut artists = Vec::new();
    let mut albums = Vec::new();
    let mut songs = Vec::new();
    for r in results {
        match r["wrapperType"].as_str().unwrap_or("") {
            "artist" => {
                if artists.len() < 3 {
                    if let Some(v) = parse_artist(r, true) {
                        artists.push(v);
                    }
                }
            }
            "collection" => {
                if albums.len() < 5 {
                    if let Some(v) = parse_album(r, true) {
                        albums.push(v);
                    }
                }
            }
            "track" => {
                if songs.len() < 15 {
                    if let Some(v) = parse_song(r) {
                        songs.push(v);
                    }
                }
            }
            _ => (),
        }
    }
    let mut out = Vec::with_capacity(artists.len() + albums.len() + songs.len());
    out.extend(artists);
    out.extend(albums);
    out.extend(songs);
    Ok(out)
}
fn lookup_tracks(region: &str, id: &str, kind: &str) -> Result<Vec<Value>, &'static str> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Invalid catalog item");
    }
    let limit = if kind == "artist" { "&limit=25" } else { "&limit=50" };
    let url = format!(
        "https://itunes.apple.com/lookup?id={id}&country={region}&entity=song{limit}"
    );
    let j = itunes_get(&url)?;
    Ok(j["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["wrapperType"].as_str() == Some("track"))
        .filter_map(parse_song)
        .collect())
}
/// Why LibraryReader.exe gave up, for the player.
pub fn reason(code: Option<i32>) -> &'static str {
    match code {
        Some(2) => "Open Apple Music first",
        Some(4) => "No songs found in this list",
        Some(6) => "Press Triangle to reload the list",
        Some(8) => "Apple Music did not answer",
        Some(9) => "Song not found in Apple Music",
        Some(10) => "Apple Music showed no Play option",
        Some(11) => "Expand the Apple Music sidebar",
        _ => "Could not read Apple Music",
    }
}
pub fn ui_control(mode: &str) -> Result<Value, &'static str> {
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new(crate::apple::scripts_dir().join("LibraryReader.exe"))
        .arg(mode)
        .env("AMVI_GAME_PID", std::process::id().to_string())
        .creation_flags(0x08000000)
        .output()
        .map_err(|_| "LibraryReader.exe missing")?;
    if output.status.code() != Some(0) {
        return Err(reason(output.status.code()));
    }
    serde_json::from_slice(&output.stdout).map_err(|_| "Control unavailable")
}
fn desktop(cmd: &str, q: &str, uri: &str) -> Result<(), &'static str> {
    use std::os::windows::process::CommandExt;
    let mut helper =
        std::process::Command::new(crate::apple::scripts_dir().join("LibraryReader.exe"));
    match cmd {
        "list" => helper.args(["playlists"]),
        "open" => helper.args(["open", uri, q]),
        "station" => helper.args(["station", uri, q]),
        _ => {
            // row id, then "kind|list id|place in the list"
            let at: Vec<&str> = uri.split('|').collect();
            if q.len() != 64 || !q.bytes().all(|b| b.is_ascii_hexdigit()) || at.len() != 3 {
                return Err("Press Triangle to reload the list");
            }
            let verb = if cmd == "stationat" { "stationat" } else { "playat" };
            helper.args([verb, q, at[0], at[1], at[2]])
        }
    };
    let output = helper
        .env("AMVI_GAME_PID", std::process::id().to_string())
        .creation_flags(0x08000000)
        .output()
        .map_err(|_| "LibraryReader.exe missing")?;
    if output.status.code() != Some(0) {
        return Err(reason(output.status.code()));
    }
    if cmd == "list" {
        let rows: Vec<Value> =
            serde_json::from_slice(&output.stdout).map_err(|_| "Unreadable playlists")?;
        emit(
            "apple:list",
            &json!({"kind":"playlists","items":rows}).to_string(),
        );
    }
    Ok(())
}
#[test]
fn identifiers() {
    assert_eq!(encode("a & b"), "a%20%26%20b");
}
#[cfg(test)]
#[test]
#[ignore]
fn public_search() {
    let rows = search("us", "jazz").unwrap();
    assert!(!rows.is_empty());
    println!("Apple catalog returned {} tracks", rows.len());
}
