use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::util::*;

const WATCH_URL: &str = "https://www.youtube.com/watch?v=";
const PLAYLIST_URL: &str = "https://www.youtube.com/playlist?list=";
const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";
const QUALITY_HEIGHTS: [&str; 5] = ["360p", "480p", "720p", "1080p", "2160p"];
const MAX_HISTORY: usize = 100;
const MAX_PLAYLISTS: usize = 20;
const MAX_PLAYLIST_ENTRIES: usize = 200;
const MAX_SEARCH_RESULTS: usize = 15;

fn ensure_dirs() {
    let p = paths();
    ensure_dir(&p.state_dir);
    ensure_dir(&p.yt_cache_dir);
}

fn yt_cache_path(video_id: &str) -> String {
    format!("{}/{}.mp4", paths().yt_cache_dir, video_id)
}

fn yt_dlp_binary() -> String {
    if Path::new("/usr/bin/yt-dlp").exists() {
        "/usr/bin/yt-dlp".into()
    } else {
        which("yt-dlp").unwrap_or_default()
    }
}

fn load_config() -> (String, i64) {
    let data = read_json_obj(&paths().config_file);
    let mut quality = data.get("youtubeQuality").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if !QUALITY_HEIGHTS.contains(&quality.as_str()) {
        quality = "720p".into();
    }
    let days_raw = data.get("cacheRetentionDays");
    let mut days: i64 = match days_raw {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(30.0) as i64,
        _ => 30,
    };
    days = days.clamp(1, 365);
    (quality, days)
}

// ---------------------------------------------------------------- URL parsing

fn youtube_domain(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    // Prefer an explicit http(s) URL.
    for scheme in ["https://", "http://"] {
        if let Some(start) = text.find(scheme) {
            let rest = &text[start..];
            let end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
                .unwrap_or(rest.len());
            return Some(rest[..end].to_string());
        }
    }
    let lower = text.to_lowercase();
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find("youtube") {
        let idx = search_from + rel;
        let tail = &lower[idx..];
        for domain in ["youtube.com/", "youtu.be/", "youtube-nocookie.com/"] {
            if tail.starts_with(domain) {
                let mut start = idx;
                for prefix in ["music.", "www.", "m."] {
                    if lower[..start].ends_with(prefix) {
                        start -= prefix.len();
                        break;
                    }
                }
                let end = text[start..]
                    .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
                    .map(|e| start + e)
                    .unwrap_or(text.len());
                return Some(text[start..end].to_string());
            }
        }
        search_from = idx + 1;
        if search_from >= bytes.len() {
            break;
        }
    }
    Some(text.to_string())
}

fn video_parsed(video_id: &str) -> Value {
    json!({
        "kind": "video",
        "id": format!("v:{}", video_id),
        "videoId": video_id,
        "url": format!("{}{}", WATCH_URL, video_id),
    })
}

fn playlist_parsed(playlist_id: &str) -> Value {
    json!({
        "kind": "playlist",
        "id": format!("pl:{}", playlist_id),
        "playlistId": playlist_id,
        "url": format!("{}{}", PLAYLIST_URL, playlist_id),
    })
}

pub fn parse_youtube_url(text: &str) -> Option<Value> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let mut candidate = youtube_domain(text)?;
    candidate = candidate
        .trim()
        .trim_end_matches(|c: char| ".,;:!?)]}'\"".contains(c))
        .to_string();
    if !candidate.to_lowercase().starts_with("http://") && !candidate.to_lowercase().starts_with("https://") {
        candidate = format!("https://{}", candidate);
    }
    let (host, path, query) = parse_url_parts(&candidate)?;
    if host == "youtu.be" || host == "www.youtu.be" {
        let trimmed = path.trim_matches('/');
        let video_id = trimmed.split('/').next().unwrap_or("");
        if is_video_id(video_id) {
            return Some(video_parsed(video_id));
        }
        return None;
    }
    if matches!(
        host.as_str(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com"
            | "youtube-nocookie.com" | "www.youtube-nocookie.com"
    ) {
        if path.starts_with("/watch") {
            if let Some(video_id) = query_value(&query, "v") {
                if is_video_id(&video_id) {
                    return Some(video_parsed(&video_id));
                }
            }
        }
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 && matches!(parts[0], "shorts" | "live" | "embed" | "v") {
            if is_video_id(parts[1]) {
                return Some(video_parsed(parts[1]));
            }
        }
        if path.starts_with("/playlist") {
            if let Some(pid) = query_value(&query, "list") {
                if is_playlist_id(&pid) {
                    return Some(playlist_parsed(&pid));
                }
            }
        }
    }
    None
}

fn canonical_from_id(kind: &str, ident: &str) -> Option<Value> {
    if kind == "video" && is_video_id(ident) {
        return Some(video_parsed(ident));
    }
    if kind == "playlist" && is_playlist_id(ident) {
        return Some(playlist_parsed(ident));
    }
    None
}

// ---------------------------------------------------------------- history

fn normalize_history_entry(raw: &Value) -> Option<Value> {
    if !raw.is_object() {
        return None;
    }
    let mut parsed = raw.get("url").and_then(|v| v.as_str()).and_then(parse_youtube_url);
    if parsed.is_none() {
        let kind = raw.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        if kind == "video" {
            parsed = canonical_from_id("video", raw.get("videoId").and_then(|v| v.as_str()).unwrap_or(""));
        } else if kind == "playlist" {
            parsed = canonical_from_id("playlist", raw.get("playlistId").and_then(|v| v.as_str()).unwrap_or(""));
        }
    }
    let parsed = parsed?;
    let kind = parsed.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    let mut entry = Map::new();
    entry.insert("id".into(), parsed.get("id").cloned().unwrap_or(json!("")));
    entry.insert("kind".into(), json!(kind));
    entry.insert("url".into(), parsed.get("url").cloned().unwrap_or(json!("")));
    entry.insert("title".into(), json!(clean_text(raw.get("title"), 300)));
    entry.insert("channel".into(), json!(clean_text(raw.get("channel"), 120)));
    entry.insert("duration".into(), json!(clean_text(raw.get("duration"), 32)));
    entry.insert("addedAt".into(), json!(value_int(raw.get("addedAt")).max(0)));
    entry.insert("lastPlayedAt".into(), json!(value_int(raw.get("lastPlayedAt")).max(0)));
    entry.insert("playCount".into(), json!(value_int(raw.get("playCount")).max(0)));
    if kind == "video" {
        entry.insert("videoId".into(), parsed.get("videoId").cloned().unwrap_or(json!("")));
    } else {
        entry.insert("playlistId".into(), parsed.get("playlistId").cloned().unwrap_or(json!("")));
    }
    Some(Value::Object(entry))
}

fn public_entry(entry: &Value) -> Value {
    let mut item = entry.clone();
    if entry.get("kind").and_then(|v| v.as_str()) == Some("video") {
        if let Some(obj) = item.as_object_mut() {
            let vid = entry.get("videoId").and_then(|v| v.as_str()).unwrap_or("");
            obj.insert("path".into(), json!(yt_cache_path(vid)));
        }
    }
    item
}

fn load_history() -> Vec<Value> {
    ensure_dirs();
    let raw = read_json(&format!("{}/history.json", paths().state_dir));
    let list: Vec<Value> = match raw {
        Some(Value::Object(mut map)) => match map.remove("entries") {
            Some(Value::Array(arr)) => arr,
            _ => Vec::new(),
        },
        Some(Value::Array(arr)) => arr,
        _ => Vec::new(),
    };
    let mut entries = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for item in list.into_iter().take(MAX_HISTORY * 2) {
        let norm = match normalize_history_entry(&item) {
            Some(n) => n,
            None => continue,
        };
        let id = norm.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if seen.contains(&id) {
            continue;
        }
        seen.insert(id);
        entries.push(norm);
        if entries.len() >= MAX_HISTORY {
            break;
        }
    }
    sort_history(&mut entries);
    entries
}

fn sort_history(entries: &mut [Value]) {
    entries.sort_by(|a, b| {
        let aa = -value_int(a.get("addedAt"));
        let ba = -value_int(b.get("addedAt"));
        aa.cmp(&ba).then_with(|| {
            a.get("id").and_then(|v| v.as_str()).unwrap_or("")
                .cmp(b.get("id").and_then(|v| v.as_str()).unwrap_or(""))
        })
    });
}

fn save_history(entries: &[Value]) {
    let trimmed: Vec<Value> = entries.iter().take(MAX_HISTORY).cloned().collect();
    let _ = write_json_atomic(
        &format!("{}/history.json", paths().state_dir),
        &json!({"version": 1, "entries": trimmed}),
    );
}

fn public_history(entries: Option<&[Value]>) -> Value {
    let owned;
    let slice: &[Value] = match entries {
        Some(e) => e,
        None => {
            owned = load_history();
            &owned
        }
    };
    Value::Array(slice.iter().map(public_entry).collect())
}

fn upsert_history(
    parsed: &Value,
    title: Option<&str>,
    channel: Option<&str>,
    duration: Option<&str>,
    touch_play: bool,
    added_now: bool,
) -> (Value, Vec<Value>) {
    let mut entries = load_history();
    let parsed_id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let kind = parsed.get("kind").and_then(|v| v.as_str()).unwrap_or("video").to_string();
    let now = now_ms();
    let existing_idx = entries.iter().position(|e| e.get("id").and_then(|v| v.as_str()) == Some(&parsed_id));
    let mut entry: Map<String, Value> = if let Some(idx) = existing_idx {
        entries[idx].as_object().cloned().unwrap_or_default()
    } else {
        let mut m = Map::new();
        m.insert("id".into(), json!(parsed_id));
        m.insert("kind".into(), json!(kind));
        m.insert("url".into(), parsed.get("url").cloned().unwrap_or(json!("")));
        m.insert("title".into(), json!(""));
        m.insert("channel".into(), json!(""));
        m.insert("duration".into(), json!(""));
        m.insert("addedAt".into(), json!(now));
        m.insert("lastPlayedAt".into(), json!(0));
        m.insert("playCount".into(), json!(0));
        m
    };
    entry.insert("url".into(), parsed.get("url").cloned().unwrap_or(json!("")));
    entry.insert("kind".into(), json!(kind));
    if kind == "video" {
        entry.insert("videoId".into(), parsed.get("videoId").cloned().unwrap_or(json!("")));
        entry.remove("playlistId");
    } else {
        entry.insert("playlistId".into(), parsed.get("playlistId").cloned().unwrap_or(json!("")));
        entry.remove("videoId");
    }
    if let Some(t) = title {
        let cleaned = clean_raw(t, 300);
        if !cleaned.is_empty() {
            entry.insert("title".into(), json!(cleaned));
        }
    }
    if let Some(c) = channel {
        let cleaned = clean_raw(c, 120);
        if !cleaned.is_empty() {
            entry.insert("channel".into(), json!(cleaned));
        }
    }
    if let Some(d) = duration {
        let cleaned = clean_raw(d, 32);
        if !cleaned.is_empty() {
            entry.insert("duration".into(), json!(cleaned));
        }
    }
    if added_now {
        entry.insert("addedAt".into(), json!(now));
    }
    if touch_play {
        entry.insert("lastPlayedAt".into(), json!(now));
        let count = entry.get("playCount").map(|v| value_int(Some(v))).unwrap_or(0) + 1;
        entry.insert("playCount".into(), json!(count));
    }
    let entry_value = Value::Object(entry);
    entries.retain(|e| e.get("id").and_then(|v| v.as_str()) != Some(&parsed_id));
    entries.insert(0, entry_value.clone());
    sort_history(&mut entries);
    save_history(&entries);
    (entry_value, load_history())
}

fn fetch_oembed(url: &str) -> (String, String) {
    let endpoint = format!(
        "https://www.youtube.com/oembed?url={}&format=json",
        url_encode(url, false)
    );
    match curl_get(&endpoint, &[("User-Agent", USER_AGENT), ("Accept", "application/json")], 5.0, 65536) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes).to_string();
            if let Ok(Value::Object(data)) = serde_json::from_str::<Value>(&text) {
                let title = clean_text(data.get("title"), 300);
                let author = clean_text(data.get("author_name"), 120);
                return (title, author);
            }
            (String::new(), String::new())
        }
        Err(_) => (String::new(), String::new()),
    }
}

// ---------------------------------------------------------------- playlists

fn normalize_playlist_video(raw: &Value) -> Option<Value> {
    if !raw.is_object() {
        return None;
    }
    let vid = raw.get("videoId").and_then(|v| v.as_str()).unwrap_or("");
    if !is_video_id(vid) {
        return None;
    }
    let mut name = clean_text(raw.get("name"), 256);
    if name.is_empty() {
        name = format!("YouTube video {}", vid);
    }
    Some(json!({
        "path": yt_cache_path(vid),
        "name": name,
        "kind": "youtube",
        "videoId": vid,
        "url": format!("{}{}", WATCH_URL, vid),
        "channel": clean_text(raw.get("channel"), 120),
        "duration": clean_text(raw.get("duration"), 32),
    }))
}

fn normalize_playlist(raw: &Value) -> Option<Value> {
    if !raw.is_object() {
        return None;
    }
    let mut pid = raw.get("playlistId").and_then(|v| v.as_str()).map(|s| s.to_string());
    if pid.is_none() {
        if let Some(ident) = raw.get("id").and_then(|v| v.as_str()) {
            if let Some(rest) = ident.strip_prefix("ytpl:") {
                pid = Some(rest.to_string());
            }
        }
    }
    let pid = pid?;
    if !is_playlist_id(&pid) {
        return None;
    }
    let mut name = clean_text(raw.get("name"), 160);
    if name.is_empty() {
        name = "YouTube playlist".into();
    }
    let mut videos = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if let Some(source) = raw.get("videos").and_then(|v| v.as_array()) {
        for item in source.iter().take(MAX_PLAYLIST_ENTRIES) {
            if let Some(norm) = normalize_playlist_video(item) {
                let vid = norm.get("videoId").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if seen.contains(&vid) {
                    continue;
                }
                seen.insert(vid);
                videos.push(norm);
            }
        }
    }
    if videos.is_empty() {
        return None;
    }
    Some(json!({
        "id": format!("ytpl:{}", pid),
        "playlistId": pid,
        "name": name,
        "kind": "youtube",
        "source": format!("{}{}", PLAYLIST_URL, pid),
        "videos": videos,
    }))
}

fn load_playlists() -> Vec<Value> {
    ensure_dirs();
    let raw = read_json(&format!("{}/yt-playlists.json", paths().state_dir));
    let list: Vec<Value> = match raw {
        Some(Value::Object(mut map)) => match map.remove("playlists") {
            Some(Value::Array(arr)) => arr,
            _ => Vec::new(),
        },
        Some(Value::Array(arr)) => arr,
        _ => Vec::new(),
    };
    let mut playlists = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for item in list.into_iter().take(MAX_PLAYLISTS * 2) {
        let norm = match normalize_playlist(&item) {
            Some(n) => n,
            None => continue,
        };
        let id = norm.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if seen.contains(&id) {
            continue;
        }
        seen.insert(id);
        playlists.push(norm);
        if playlists.len() >= MAX_PLAYLISTS {
            break;
        }
    }
    playlists
}

fn save_playlists(playlists: &[Value]) {
    let trimmed: Vec<Value> = playlists.iter().take(MAX_PLAYLISTS).cloned().collect();
    let _ = write_json_atomic(
        &format!("{}/yt-playlists.json", paths().state_dir),
        &json!({"version": 1, "playlists": trimmed}),
    );
}

// ---------------------------------------------------------------- commands

fn cmd_playlists() -> i32 {
    out_json(&json!({"ok": true, "playlists": load_playlists()}));
    0
}

fn cmd_history() -> i32 {
    out_json(&json!({"ok": true, "history": public_history(None)}));
    0
}

fn cmd_link(args: &[String]) -> i32 {
    if args.is_empty() {
        err_json("missing YouTube link");
        return 1;
    }
    let joined = args.join(" ");
    let parsed = match parse_youtube_url(&joined) {
        Some(p) => p,
        None => {
            err_json("not a supported YouTube link");
            return 1;
        }
    };
    let entries = load_history();
    let parsed_id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let existing = entries.iter().find(|e| e.get("id").and_then(|v| v.as_str()) == Some(parsed_id));
    let mut title = existing.and_then(|e| e.get("title")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut channel = existing.and_then(|e| e.get("channel")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    if title.is_empty() && parsed.get("kind").and_then(|v| v.as_str()) == Some("video") {
        let url = parsed.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let (ft, fc) = fetch_oembed(url);
        if !ft.is_empty() {
            title = ft;
        }
        if !fc.is_empty() && channel.is_empty() {
            channel = fc;
        }
    }
    let title_opt = if title.is_empty() { None } else { Some(title.as_str()) };
    let channel_opt = if channel.is_empty() { None } else { Some(channel.as_str()) };
    let (entry, updated) = upsert_history(&parsed, title_opt, channel_opt, None, false, true);
    out_json(&json!({
        "ok": true,
        "entry": public_entry(&entry),
        "history": public_history(Some(&updated)),
    }));
    0
}

fn cmd_remember(args: &[String]) -> i32 {
    if args.is_empty() || !is_video_id(&args[0]) {
        err_json("invalid video id");
        return 1;
    }
    let vid = &args[0];
    let mut title = args.get(1).cloned().unwrap_or_default();
    let mut channel = args.get(2).cloned().unwrap_or_default();
    let duration = args.get(3).cloned().unwrap_or_default();
    let parsed = video_parsed(vid);
    if title.is_empty() {
        let url = parsed.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let (ft, fc) = fetch_oembed(url);
        if !ft.is_empty() {
            title = ft;
        }
        if !fc.is_empty() && channel.is_empty() {
            channel = fc;
        }
    }
    let (entry, updated) = upsert_history(&parsed, Some(&title), Some(&channel), Some(&duration), false, true);
    out_json(&json!({
        "ok": true,
        "entry": public_entry(&entry),
        "history": public_history(Some(&updated)),
    }));
    0
}

fn cmd_touch(args: &[String]) -> i32 {
    if args.is_empty() || !is_video_id(&args[0]) {
        err_json("invalid video id");
        return 1;
    }
    let vid = &args[0];
    let title = args.get(1).cloned().unwrap_or_default();
    let channel = args.get(2).cloned().unwrap_or_default();
    let duration = args.get(3).cloned().unwrap_or_default();
    let parsed = video_parsed(vid);
    let mut entries = load_history();
    let parsed_id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let now = now_ms();
    if let Some(idx) = entries.iter().position(|e| e.get("id").and_then(|v| v.as_str()) == Some(parsed_id)) {
        if let Some(obj) = entries[idx].as_object_mut() {
            obj.insert("lastPlayedAt".into(), json!(now));
            let count = obj.get("playCount").map(|v| value_int(Some(v))).unwrap_or(0) + 1;
            obj.insert("playCount".into(), json!(count));
            let ct = clean_raw(&title, 300);
            if obj.get("title").and_then(|v| v.as_str()).map(|s| s.is_empty()).unwrap_or(true) && !ct.is_empty() {
                obj.insert("title".into(), json!(ct));
            }
            let cc = clean_raw(&channel, 120);
            if obj.get("channel").and_then(|v| v.as_str()).map(|s| s.is_empty()).unwrap_or(true) && !cc.is_empty() {
                obj.insert("channel".into(), json!(cc));
            }
            let cd = clean_raw(&duration, 32);
            if obj.get("duration").and_then(|v| v.as_str()).map(|s| s.is_empty()).unwrap_or(true) && !cd.is_empty() {
                obj.insert("duration".into(), json!(cd));
            }
        }
        save_history(&entries);
        out_json(&json!({"ok": true, "history": public_history(Some(&entries))}));
        return 0;
    }
    let (entry, updated) = upsert_history(&parsed, Some(&title), Some(&channel), Some(&duration), true, true);
    out_json(&json!({
        "ok": true,
        "entry": public_entry(&entry),
        "history": public_history(Some(&updated)),
    }));
    0
}

fn cmd_prune() -> i32 {
    let (_, days) = load_config();
    let cutoff_ms = now_ms() - days * 24 * 60 * 60 * 1000;
    ensure_dirs();
    let history = load_history();
    let mut last_played: HashMap<String, i64> = HashMap::new();
    for item in &history {
        if item.get("kind").and_then(|v| v.as_str()) == Some("video") {
            let vid = item.get("videoId").and_then(|v| v.as_str()).unwrap_or("");
            let last = value_int(item.get("lastPlayedAt"));
            if is_video_id(vid) && last > 0 {
                let e = last_played.entry(vid.to_string()).or_insert(0);
                if last > *e {
                    *e = last;
                }
            }
        }
    }
    let mut removed_files = 0i64;
    let mut removed_bytes = 0i64;
    let mut kept = 0i64;
    let dir = &paths().yt_cache_dir;
    let mut names: Vec<String> = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            names.push(entry.file_name().to_string_lossy().to_string());
        }
    }
    names.sort();
    for name in names {
        let path = format!("{}/{}", dir, name);
        let meta = match fs::metadata(&path) {
            Ok(m) if m.is_file() => m,
            _ => continue,
        };
        let vid = name.split('.').next().unwrap_or("");
        let mut played_at = if is_video_id(vid) { *last_played.get(vid).unwrap_or(&0) } else { 0 };
        if played_at <= 0 {
            let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
            let atime = meta.accessed().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
            played_at = mtime.max(atime) * 1000;
        }
        if played_at < cutoff_ms {
            if fs::remove_file(&path).is_ok() {
                removed_files += 1;
                removed_bytes += meta.len() as i64;
            }
        } else {
            kept += 1;
        }
    }
    out_json(&json!({
        "ok": true,
        "removedFiles": removed_files,
        "removedBytes": removed_bytes,
        "remainingFiles": kept,
        "retentionDays": days,
    }));
    0
}

fn cmd_remove(args: &[String]) -> i32 {
    if args.is_empty() {
        err_json("missing history id");
        return 1;
    }
    let target = &args[0];
    let entries = load_history();
    let kept: Vec<Value> = entries
        .into_iter()
        .filter(|item| item.get("id").and_then(|v| v.as_str()) != Some(target.as_str()))
        .collect();
    save_history(&kept);
    out_json(&json!({"ok": true, "history": public_history(Some(&kept))}));
    0
}

fn cmd_forget_playlist(args: &[String]) -> i32 {
    if args.is_empty() {
        err_json("missing playlist id");
        return 1;
    }
    let mut target = args[0].clone();
    if let Some(pid) = target.strip_prefix("ytpl:") {
        target = pid.to_string();
    }
    let full_id = format!("ytpl:{}", target);
    let kept: Vec<Value> = load_playlists()
        .into_iter()
        .filter(|p| {
            let id = p.get("id").and_then(|v| v.as_str()).unwrap_or("");
            id != full_id.as_str() && id != target.as_str()
        })
        .collect();
    save_playlists(&kept);
    out_json(&json!({"ok": true, "playlists": kept}));
    0
}

// ---------------------------------------------------------------- search

fn parse_renderer_text(node: Option<&Value>) -> String {
    let node = match node {
        Some(Value::Object(m)) => m,
        _ => return String::new(),
    };
    if let Some(s) = node.get("simpleText").and_then(|v| v.as_str()) {
        return clean_raw(s, 400);
    }
    if let Some(runs) = node.get("runs").and_then(|v| v.as_array()) {
        let mut out = String::new();
        for run in runs {
            if let Some(t) = run.get("text").and_then(|v| v.as_str()) {
                out.push_str(t);
            }
        }
        return clean_raw(&out, 400);
    }
    String::new()
}

fn parse_video_renderer(renderer: &Value) -> Option<Value> {
    if !renderer.is_object() {
        return None;
    }
    let vid = renderer.get("videoId").and_then(|v| v.as_str()).unwrap_or("");
    if !is_video_id(vid) {
        return None;
    }
    let mut title = parse_renderer_text(renderer.get("title"));
    if title.is_empty() {
        title = parse_renderer_text(renderer.get("headline"));
    }
    if title.is_empty() {
        return None;
    }
    let mut channel = String::new();
    for key in ["longBylineText", "ownerText", "shortBylineText"] {
        channel = parse_renderer_text(renderer.get(key));
        if !channel.is_empty() {
            break;
        }
    }
    let duration = parse_renderer_text(renderer.get("lengthText"));
    let mut views = parse_renderer_text(renderer.get("viewCountText"));
    if views.is_empty() {
        views = parse_renderer_text(renderer.get("shortViewCountText"));
    }
    let published = parse_renderer_text(renderer.get("publishedTimeText"));
    Some(json!({
        "videoId": vid,
        "url": format!("{}{}", WATCH_URL, vid),
        "title": truncate_chars(&title, 300),
        "channel": truncate_chars(&channel, 120),
        "duration": truncate_chars(&duration, 32),
        "views": truncate_chars(&views, 64),
        "published": truncate_chars(&published, 64),
    }))
}

fn extract_ytinitial(page: &str) -> Option<&str> {
    for needle in ["var ytInitialData", "ytInitialData"] {
        let pos = match page.find(needle) {
            Some(p) => p,
            None => continue,
        };
        let rest = &page[pos + needle.len()..];
        let eq = match rest.find('=') {
            Some(e) => e,
            None => continue,
        };
        let after = rest[eq + 1..].trim_start();
        if !after.starts_with('{') {
            continue;
        }
        if let Some(end) = after.find("};") {
            return Some(&after[..end + 1]);
        }
    }
    None
}

fn extract_search_videos(page: &str, limit: usize) -> Vec<Value> {
    let json_text = match extract_ytinitial(page) {
        Some(t) => t,
        None => return Vec::new(),
    };
    let root: Value = match serde_json::from_str(json_text) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let mut videos: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut stack: Vec<&Value> = vec![&root];
    let mut visited = 0usize;
    while let Some(node) = stack.pop() {
        if videos.len() >= limit {
            break;
        }
        visited += 1;
        if visited > 60000 {
            break;
        }
        match node {
            Value::Object(map) => {
                for key in ["videoRenderer", "compactVideoRenderer"] {
                    if let Some(renderer) = map.get(key) {
                        if renderer.is_object() {
                            if let Some(video) = parse_video_renderer(renderer) {
                                let vid = video.get("videoId").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                if !seen.contains(&vid) {
                                    seen.insert(vid);
                                    videos.push(video);
                                    if videos.len() >= limit {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                if videos.len() >= limit {
                    break;
                }
                let values: Vec<&Value> = map.values().collect();
                for value in values.into_iter().rev() {
                    if value.is_object() || value.is_array() {
                        stack.push(value);
                    }
                }
            }
            Value::Array(arr) => {
                for item in arr.iter().rev() {
                    if item.is_object() || item.is_array() {
                        stack.push(item);
                    }
                }
            }
            _ => {}
        }
    }
    videos
}

fn cmd_search(args: &[String]) -> i32 {
    let query = clean_raw(&args.join(" "), 200);
    if query.is_empty() {
        err_json("empty search query");
        return 1;
    }
    let url = format!(
        "https://www.youtube.com/results?search_query={}&sp=EgIQAQ%253D%253D&hl=en&gl=US",
        url_encode(&query, true)
    );
    let bytes = match curl_get(
        &url,
        &[
            ("User-Agent", USER_AGENT),
            ("Accept-Language", "en-US,en;q=0.9"),
            ("Accept", "text/html,application/xhtml+xml"),
        ],
        9.0,
        4_000_000,
    ) {
        Ok(b) => b,
        Err(_) => {
            err_json("YouTube search request failed");
            return 1;
        }
    };
    let page = String::from_utf8_lossy(&bytes).to_string();
    let results = extract_search_videos(&page, MAX_SEARCH_RESULTS);
    out_json(&json!({"ok": true, "query": query, "results": results}));
    0
}

fn format_duration(seconds: Option<&Value>) -> String {
    let total = match seconds {
        Some(Value::Number(n)) => Some(n.as_f64().unwrap_or(-1.0) as i64),
        Some(Value::String(s)) => s.trim().parse::<f64>().map(|f| f as i64).ok(),
        _ => None,
    };
    let total = match total {
        Some(t) if t >= 0 => t,
        _ => return String::new(),
    };
    if total >= 3600 {
        format!("{}:{:02}:{:02}", total / 3600, (total % 3600) / 60, total % 60)
    } else {
        format!("{}:{:02}", total / 60, total % 60)
    }
}

fn update_history_playlist_title(playlist_id: &str, title: &str) -> Vec<Value> {
    let mut entries = load_history();
    let target = format!("pl:{}", playlist_id);
    let mut changed = false;
    if !title.is_empty() {
        for item in entries.iter_mut() {
            if item.get("id").and_then(|v| v.as_str()) == Some(target.as_str()) {
                if item.get("title").and_then(|v| v.as_str()).unwrap_or("") != title {
                    if let Some(obj) = item.as_object_mut() {
                        obj.insert("title".into(), json!(title));
                    }
                    changed = true;
                }
            }
        }
    }
    if changed {
        save_history(&entries);
    }
    entries
}

fn cmd_playlist(args: &[String]) -> i32 {
    if args.is_empty() {
        err_json("missing playlist link or id");
        return 1;
    }
    let token = args.join(" ").trim().to_string();
    let pid = match parse_youtube_url(&token) {
        Some(parsed) if parsed.get("kind").and_then(|v| v.as_str()) == Some("playlist") => {
            parsed.get("playlistId").and_then(|v| v.as_str()).unwrap_or("").to_string()
        }
        _ if is_playlist_id(&token) => token.clone(),
        _ => {
            err_json("not a supported YouTube playlist link");
            return 1;
        }
    };
    let ytdlp = yt_dlp_binary();
    if ytdlp.is_empty() {
        err_json("yt-dlp is not installed");
        return 1;
    }
    let url = format!("{}{}", PLAYLIST_URL, pid);
    let result = run_capture(
        &[
            ytdlp,
            "--no-warnings".into(),
            "--flat-playlist".into(),
            "--playlist-end".into(),
            MAX_PLAYLIST_ENTRIES.to_string(),
            "-J".into(),
            url.clone(),
        ],
        35.0,
    );
    if result.code == 124 {
        err_json("playlist request timed out");
        return 1;
    }
    if result.code != 0 {
        let stderr = result.stderr.trim().to_string();
        let detail = stderr.lines().last().map(|l| clean_raw(l, 160)).unwrap_or_default();
        err_json(if detail.is_empty() { "could not load playlist" } else { &detail });
        return 1;
    }
    let data: Value = match serde_json::from_str::<Value>(&result.stdout) {
        Ok(v) if v.is_object() => v,
        _ => {
            err_json("invalid playlist response");
            return 1;
        }
    };
    let mut title = clean_text(data.get("title"), 160);
    if title.is_empty() {
        title = "YouTube playlist".into();
    }
    let source_entries = data.get("entries").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut videos = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for entry in source_entries.iter().take(MAX_PLAYLIST_ENTRIES) {
        if !entry.is_object() {
            continue;
        }
        let vid = match entry.get("id").and_then(|v| v.as_str()) {
            Some(v) if is_video_id(v) => v,
            _ => continue,
        };
        if seen.contains(vid) {
            continue;
        }
        seen.insert(vid.to_string());
        let mut name = clean_text(entry.get("title"), 256);
        if name.is_empty() {
            name = format!("YouTube video {}", vid);
        }
        let channel_raw = entry.get("channel").filter(|v| v.is_string()).or_else(|| entry.get("uploader"));
        let channel = clean_text(channel_raw, 120);
        let duration = format_duration(entry.get("duration"));
        videos.push(json!({
            "path": yt_cache_path(vid),
            "name": name,
            "kind": "youtube",
            "videoId": vid,
            "url": format!("{}{}", WATCH_URL, vid),
            "channel": channel,
            "duration": duration,
        }));
    }
    if videos.is_empty() {
        err_json("no videos found in playlist");
        return 1;
    }
    let playlist = json!({
        "id": format!("ytpl:{}", pid),
        "playlistId": pid,
        "name": title,
        "kind": "youtube",
        "source": url,
        "videos": videos,
    });
    let playlist_id = playlist.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut playlists: Vec<Value> = load_playlists()
        .into_iter()
        .filter(|p| p.get("id").and_then(|v| v.as_str()) != Some(playlist_id.as_str()))
        .collect();
    playlists.insert(0, playlist.clone());
    playlists.truncate(MAX_PLAYLISTS);
    save_playlists(&playlists);
    let history_entries = update_history_playlist_title(&pid, &title);
    out_json(&json!({
        "ok": true,
        "playlist": playlist,
        "history": public_history(Some(&history_entries)),
    }));
    0
}

fn cmd_download(args: &[String]) -> i32 {
    fn emit_result(ok: bool, extra: Value) {
        let mut payload = Map::new();
        payload.insert("ok".into(), json!(ok));
        if let Value::Object(m) = extra {
            for (k, v) in m {
                payload.insert(k, v);
            }
        }
        println!("RESULT:{}", serde_json::to_string(&Value::Object(payload)).unwrap_or_default());
    }
    if args.is_empty() || !is_video_id(&args[0]) {
        emit_result(false, json!({"error": "invalid video id"}));
        return 1;
    }
    let vid = &args[0];
    ensure_dirs();
    let path = yt_cache_path(vid);
    if let Ok(meta) = fs::metadata(&path) {
        if meta.is_file() && meta.len() > 0 {
            emit_result(true, json!({"path": path, "videoId": vid, "cached": true}));
            return 0;
        }
    }
    let ytdlp = yt_dlp_binary();
    if ytdlp.is_empty() {
        emit_result(false, json!({"error": "yt-dlp is not installed"}));
        return 1;
    }
    let (quality, _) = load_config();
    let height: i64 = quality.trim_end_matches('p').parse().unwrap_or(720);
    let fmt = format!(
        "bv*[height<={h}][ext=mp4][vcodec^=avc1]+ba[ext=m4a]/bv*[height<={h}][ext=mp4]+ba[ext=m4a]/b[height<={h}][ext=mp4]/bv*[height<={h}]+ba/b[height<={h}]/b",
        h = height
    );
    let url = format!("{}{}", WATCH_URL, vid);
    let mut child = match Command::new(&ytdlp)
        .args(["--no-warnings", "--newline", "--no-playlist", "--socket-timeout", "15", "-f", &fmt, "--merge-output-format", "mp4", "-o", &path, &url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            emit_result(false, json!({"error": clean_raw(&e.to_string(), 180)}));
            return 1;
        }
    };
    let stdout = child.stdout.take().unwrap();
    let reader = BufReader::new(stdout);
    let mut last_percent = -1i32;
    let mut tail: Vec<String> = Vec::new();
    for line in reader.lines().map_while(Result::ok) {
        let text = line.trim_end_matches(['\r', '\n']).to_string();
        if !text.is_empty() {
            tail.push(truncate_chars(&text, 240));
            if tail.len() > 6 {
                tail.remove(0);
            }
        }
        if text.contains("[download]") && text.contains('%') {
            // parse the percentage number immediately before '%'
            if let Some(pct_pos) = text.find('%') {
                let prefix = &text[..pct_pos];
                let start = prefix.rfind(|c: char| !(c.is_ascii_digit() || c == '.')).map(|i| i + 1).unwrap_or(0);
                let num = prefix[start..].trim();
                if let Ok(v) = num.parse::<f64>() {
                    let rounded = v.clamp(0.0, 100.0) as i32;
                    if rounded != last_percent {
                        last_percent = rounded;
                        println!("PROGRESS:{}", rounded);
                    }
                }
            }
        }
    }
    let status = child.wait();
    let rc = status.map(|s| s.code().unwrap_or(1)).unwrap_or(1);
    if rc != 0 {
        let detail = tail.iter().rev().find(|l| !l.is_empty() && !l.starts_with("[download]"))
            .map(|l| clean_raw(l, 180)).unwrap_or_default();
        emit_result(false, json!({"error": if detail.is_empty() { "download failed".to_string() } else { detail }}));
        return 1;
    }
    if !Path::new(&path).is_file() {
        if let Ok(rd) = fs::read_dir(&paths().yt_cache_dir) {
            let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
            names.sort();
            for name in names {
                let lower = name.to_lowercase();
                if name.starts_with(&format!("{}.", vid))
                    && !lower.ends_with(".part") && !lower.ends_with(".ytdl") && !lower.ends_with(".temp")
                    && matches!(python_splitext(&name).1.to_lowercase().as_str(), ".mp4" | ".mkv" | ".webm" | ".mov")
                {
                    let candidate = format!("{}/{}", paths().yt_cache_dir, name);
                    if let Ok(m) = fs::metadata(&candidate) {
                        if m.is_file() && m.len() > 0 {
                            let _ = fs::rename(&candidate, &path);
                            break;
                        }
                    }
                }
            }
        }
    }
    match fs::metadata(&path) {
        Ok(m) if m.is_file() && m.len() > 0 => {
            emit_result(true, json!({"path": path, "videoId": vid, "cached": false}));
            0
        }
        _ => {
            emit_result(false, json!({"error": "download finished without a video file"}));
            1
        }
    }
}

pub fn main(args: &[String]) -> i32 {
    if args.is_empty() {
        err_json("missing command");
        return 1;
    }
    let cmd = args[0].as_str();
    let rest = &args[1..];
    let result = std::panic::catch_unwind(|| match cmd {
        "history" => cmd_history(),
        "link" => cmd_link(rest),
        "remember" => cmd_remember(rest),
        "touch" => cmd_touch(rest),
        "prune" => cmd_prune(),
        "remove" => cmd_remove(rest),
        "forget-playlist" => cmd_forget_playlist(rest),
        "search" => cmd_search(rest),
        "playlist" => cmd_playlist(rest),
        "playlists" => cmd_playlists(),
        "download" => cmd_download(rest),
        _ => {
            err_json("unknown command");
            1
        }
    });
    match result {
        Ok(code) => code,
        Err(_) => {
            if cmd == "download" {
                println!("RESULT:{}", json!({"ok": false, "error": "internal error"}));
            } else {
                err_json("internal error");
            }
            1
        }
    }
}

#[allow(dead_code)]
fn _unused(_: Duration) {}
