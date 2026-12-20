//! What is in the player's library and what is a favorite: known from the kept song list, changed through the song's own
//! menu in Apple Music (LibraryReader.exe `mark`).
use crate::{covers::plain, emit};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Mutex};

/// Song -> favorite, for the songs in the library. None: not read yet.
static LIBRARY: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);
/// Favorites seen this session that are not in the library.
static OTHERS: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);

/// Title and first artist. `who` can carry the album ("Artist — Album").
fn key(title: &str, who: &str) -> String {
    let artist = who.split(" \u{2014} ").next().unwrap_or(who);
    let first = artist.split([',', '&']).next().unwrap_or(artist);
    format!("{}|{}", plain(title), plain(first))
}
/// The library's list was read or changed.
pub fn learn(rows: &[Value]) {
    let map = rows
        .iter()
        .map(|r| {
            let s = |k: &str| r[k].as_str().unwrap_or("");
            (key(s("name"), s("sub")), r["fav"] == json!(true))
        })
        .collect();
    if let Ok(mut l) = LIBRARY.lock() {
        *l = Some(map);
    }
}
/// In the library (None: not known yet), and a favorite.
pub fn known(title: &str, who: &str) -> (Option<bool>, bool) {
    if LIBRARY.lock().is_ok_and(|l| l.is_none()) {
        if let Some(rows) = crate::lists::library() {
            learn(&rows);
        }
    }
    let k = key(title, who);
    let other = OTHERS
        .lock()
        .ok()
        .and_then(|o| o.as_ref().and_then(|o| o.get(&k).copied()))
        .unwrap_or(false);
    match LIBRARY.lock() {
        Ok(l) => match l.as_ref() {
            Some(l) => (Some(l.contains_key(&k)), l.get(&k).copied().unwrap_or(other)),
            None => (None, other),
        },
        Err(_) => (None, other),
    }
}

/// `q`: what (add, remove, favorite, unfavorite), title, artist, where the song is (now, song or row), then for a row its id,
/// the list's kind and id and the place in it, and for an added song its time and album; split by 0x1f.
pub fn mark(q: &str) -> Result<(), &'static str> {
    use std::os::windows::process::CommandExt;
    let f: Vec<&str> = q.split('\u{1f}').collect();
    let &[what, title, who, from, row, kind, id, at, time, album] = f.as_slice() else {
        return Err("Try again");
    };
    let artist = who.split(" \u{2014} ").next().unwrap_or(who);
    let mut c = std::process::Command::new(crate::apple::scripts_dir().join("LibraryReader.exe"));
    match from {
        "now" => c.args(["mark", what, "now", title]),
        "row" => c.args(["markat", what, row, kind, id, at, title, artist]),
        _ => c.args(["mark", what, "song", artist, title]),
    };
    let out = c
        .env("AMVI_GAME_PID", std::process::id().to_string())
        .creation_flags(0x08000000)
        .output()
        .map_err(|_| "LibraryReader.exe missing")?;
    match out.status.code() {
        Some(0) => (),
        Some(13) => return Err("Apple Music did not remove it"),
        Some(14) => return Err("The song changed. Try again"),
        c => return Err(crate::catalog::reason(c)),
    }
    let j: Value = serde_json::from_slice(&out.stdout).map_err(|_| "Could not read Apple Music")?;
    let (library, favorite) = (j["library"] == json!(true), j["favorite"] == json!(true));
    crate::log(&format!("{what}: in the library={library}, favorite={favorite}"));
    let k = key(title, who);
    if let Ok(mut l) = LIBRARY.lock() {
        if let Some(l) = l.as_mut() {
            if library {
                l.insert(k.clone(), favorite);
            } else {
                l.remove(&k);
            }
        }
    }
    if let Ok(mut o) = OTHERS.lock() {
        o.get_or_insert_default().insert(k.clone(), favorite);
    }
    crate::lists::marked(
        |r| {
            let s = |k: &str| r[k].as_str().unwrap_or("");
            if from == "row" && kind == "library" {
                s("uri") == row
            } else {
                key(s("name"), s("sub")) == k
            }
        },
        library,
        favorite,
        (what == "add").then(|| json!({"name":title,"sub":artist,"time":time,"album":album,"fav":favorite,"uri":"0".repeat(64),"at":0})),
    );
    emit(
        "apple:marked",
        &json!({"what":what,"title":title,"artist":who,"row":row,"library":library,"favorite":favorite}).to_string(),
    );
    Ok(())
}

#[test]
fn the_same_song_from_every_screen() {
    learn(&[
        json!({"name":"On My Knees","sub":"RÜFÜS DU SOL","fav":true}),
        json!({"name":"Song","sub":"A & B","fav":false}),
    ]);
    assert_eq!(known("On My Knees", "RÜFÜS DU SOL \u{2014} Surrender"), (Some(true), true));
    assert_eq!(known("Song", "A, B"), (Some(true), false));
    assert_eq!(known("Song", "C"), (Some(false), false));
}
