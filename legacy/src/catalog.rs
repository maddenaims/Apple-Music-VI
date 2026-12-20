use crate::emit;
use serde_json::{json, Value};
use std::{env, fs, time::Duration};

fn song_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|c| c.is_ascii_digit())
}
fn items(v: &Value, search: bool) -> Vec<Value> {
    let data = if search {
        &v["results"]["songs"]["data"]
    } else {
        &v["data"]
    };
    data.as_array().into_iter().flatten().take(20).map(|song|{
    let a=&song["attributes"];
    let id=if search{&song["id"]}else{&a["playParams"]["catalogId"]};
    let label=|key:&str|a[key].as_str().unwrap_or("").chars().filter(|c|!c.is_control()).take(90).collect::<String>();
    json!({"name":label("name"),"sub":label("artistName"),"uri":id.as_str().filter(|id|song_id(id)).unwrap_or("")})
 }).collect()
}
fn encode(q: &str) -> String {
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
fn open_song(country: &str, id: &str) -> Result<(), &'static str> {
    if !song_id(id) {
        return Err("No catalog link for this song");
    }
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: usize,
            op: *const u16,
            file: *const u16,
            args: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }
    let url: Vec<u16> = format!("https://music.apple.com/{country}/song/{id}")
        .encode_utf16()
        .chain([0])
        .collect();
    let nil = std::ptr::null();
    if unsafe { ShellExecuteW(0, nil, url.as_ptr(), nil, nil, 1) } <= 32 {
        return Err("Could not open Apple Music");
    }
    Ok(())
}
pub fn handle(cmd: &str, v: &Value) -> Result<(), &'static str> {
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
    if cmd == "open" {
        return open_song(&region, v["uri"].as_str().unwrap_or(""));
    }
    let dev = read("developer.txt");
    if dev.is_empty() {
        return Err("Run Connect Apple Music first");
    }
    let search = cmd == "search";
    let path = if search {
        let term = v["q"].as_str().unwrap_or("").trim();
        if term.is_empty() || term.len() > 160 {
            return Err("Enter a song or artist");
        }
        format!(
            "catalog/{region}/search?types=songs&limit=15&term={}",
            encode(term)
        )
    } else {
        "me/library/songs?limit=20".to_string()
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(8)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut req = agent
        .get(format!("https://api.music.apple.com/v1/{path}"))
        .header("Authorization", format!("Bearer {dev}"));
    if !search {
        let user = read("user.txt");
        if user.is_empty() {
            return Err("Connect your Apple Music library");
        }
        req = req.header("Music-User-Token", user);
    }
    let mut res = req.call().map_err(|_| "Apple Music connection failed")?;
    match res.status().as_u16() {
        200 => (),
        401 => return Err("Renew developer token"),
        403 => return Err("Check Apple authorization"),
        429 => return Err("Try again later"),
        _ => return Err("Apple Music request failed"),
    }
    let body = res
        .body_mut()
        .read_to_string()
        .map_err(|_| "Apple response unavailable")?;
    let value: Value = serde_json::from_str(&body).map_err(|_| "Invalid Apple response")?;
    emit(
        "apple:list",
        &json!({"kind":cmd,"items":items(&value,search)}).to_string(),
    );
    Ok(())
}
#[test]
fn song_lists() {
    assert_eq!(encode("a & b"), "a%20%26%20b");
    assert!(!song_id("1?redirect"));
    let apple = json!({"id":"123","attributes":{"name":"One","artistName":"A","playParams":{"catalogId":"456"}}});
    assert_eq!(
        items(&json!({"results":{"songs":{"data":[apple]}}}), true)[0]["uri"],
        "123"
    );
    assert_eq!(items(&json!({"data":[apple]}), false)[0]["uri"], "456");
    assert!(items(&json!({}), true).is_empty());
}
