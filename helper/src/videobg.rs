use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::util::*;

const MAX_DIRS: usize = 32;
const MAX_DEPTH: usize = 2;
const MAX_ENTRIES: usize = 12000;
const MAX_VIDEOS: usize = 1500;
const MAX_M3U_BYTES: u64 = 256 * 1024;
const MAX_M3U_ENTRIES: usize = 500;
const MAX_PATH_LEN: usize = 4096;

const STATE_STRING_KEYS: [&str; 3] = ["video", "playlist", "previousBackground"];
const STATE_BOOL_KEYS: [&str; 4] = ["enabled", "muted", "paused", "loopPlaylist"];

pub fn default_config() -> Value {
    let p = paths();
    json!({
        "directories": [p.library_dir, "~/Videos", "~/Downloads/Video"],
        "muted": true,
        "autoAdvance": true,
        "loopPlaylist": true,
        "youtubeQuality": "720p",
        "cacheRetentionDays": 30,
        "streamCacheMb": 64,
    })
}

pub fn load_config() -> Value {
    ensure_dirs();
    let p = paths();
    if !Path::new(&p.config_file).is_file() {
        let _ = write_json_atomic(&p.config_file, &default_config());
    }
    let data = read_json_obj(&p.config_file);
    let mut cfg = default_config();
    if let Some(raw_dirs) = data.get("directories").and_then(|v| v.as_array()) {
        let mut dirs: Vec<String> = Vec::new();
        for item in raw_dirs.iter().take(MAX_DIRS) {
            let s = match item.as_str() {
                Some(s) => s.trim(),
                None => continue,
            };
            if s.is_empty() || s.contains('\0') || s.len() > 1024 {
                continue;
            }
            let expanded = expand_tilde(s);
            let path = abspath(&expanded);
            if !dirs.contains(&path) {
                dirs.push(path);
            }
        }
        if !dirs.is_empty() {
            cfg["directories"] = json!(dirs);
        }
    }
    for key in ["muted", "autoAdvance", "loopPlaylist"] {
        if let Some(b) = data.get(key).and_then(|v| v.as_bool()) {
            cfg[key] = json!(b);
        }
    }
    cfg
}

fn state_defaults(cfg: &Value) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("enabled".into(), json!(false));
    m.insert("video".into(), json!(""));
    m.insert("playlist".into(), json!("all"));
    m.insert("previousBackground".into(), json!(""));
    m.insert("muted".into(), json!(cfg.get("muted").and_then(|v| v.as_bool()).unwrap_or(true)));
    m.insert("paused".into(), json!(false));
    m.insert("loopPlaylist".into(), json!(cfg.get("loopPlaylist").and_then(|v| v.as_bool()).unwrap_or(true)));
    m
}

pub fn load_state() -> Map<String, Value> {
    let cfg = load_config();
    let defaults = state_defaults(&cfg);
    let p = paths();
    if !Path::new(&p.state_file()).is_file() {
        let _ = write_json_atomic(&p.state_file(), &Value::Object(defaults.clone()));
        return defaults;
    }
    let data = read_json_obj(&p.state_file());
    let mut state = defaults;
    for key in STATE_BOOL_KEYS {
        if let Some(b) = data.get(key).and_then(|v| v.as_bool()) {
            state.insert(key.into(), json!(b));
        }
    }
    for key in STATE_STRING_KEYS {
        if let Some(s) = data.get(key).and_then(|v| v.as_str()) {
            if !s.contains('\0') && s.len() <= MAX_PATH_LEN {
                state.insert(key.into(), json!(s));
            }
        }
    }
    if state.get("playlist").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        state.insert("playlist".into(), json!("all"));
    }
    state
}

fn write_state(state: &Map<String, Value>) -> std::io::Result<()> {
    write_json_atomic(&paths().state_file(), &Value::Object(state.clone()))
}

trait StatePath {
    fn state_file(&self) -> String;
}
impl StatePath for Paths {
    fn state_file(&self) -> String {
        format!("{}/state.json", self.state_dir)
    }
}

fn write_state_result(state: &Map<String, Value>) -> std::io::Result<()> {
    write_json_atomic(&paths().state_file(), &Value::Object(state.clone()))
}

fn video_obj(real_path: &str, display_path: &str) -> Value {
    json!({"path": real_path, "name": clean_name(display_path)})
}

struct Budget {
    entries: usize,
    videos: usize,
    truncated: bool,
}

fn scan_tree(root: &str, budget: &mut Budget) -> Vec<(String, String)> {
    let mut found = Vec::new();
    walk(root, 0, &mut found, budget);
    found
}

fn walk(directory: &str, depth: usize, found: &mut Vec<(String, String)>, budget: &mut Budget) {
    if budget.truncated {
        return;
    }
    let rd = match fs::read_dir(directory) {
        Ok(r) => r,
        Err(_) => return,
    };
    let mut entries: Vec<(String, String)> = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        entries.push((name, entry.path().to_string_lossy().to_string()));
    }
    entries.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    let mut subdirs: Vec<String> = Vec::new();
    for (name, path) in entries {
        budget.entries += 1;
        if budget.entries > MAX_ENTRIES {
            budget.truncated = true;
            return;
        }
        if name.is_empty() || name.starts_with('.') || name.contains('\0') {
            continue;
        }
        let p = Path::new(&path);
        let is_dir = fs::symlink_metadata(p).map(|m| m.is_dir()).unwrap_or(false);
        let is_file = fs::metadata(p).map(|m| m.is_file()).unwrap_or(false);
        if is_file && is_video(&name) {
            if budget.videos >= MAX_VIDEOS {
                budget.truncated = true;
                return;
            }
            budget.videos += 1;
            if let Some(real) = realpath(&path) {
                if real.len() <= MAX_PATH_LEN && is_video(&real) {
                    found.push((real, path.clone()));
                }
            }
        } else if is_dir && depth < MAX_DEPTH {
            subdirs.push(path);
        }
    }
    for sub in subdirs {
        walk(&sub, depth + 1, found, budget);
        if budget.truncated {
            return;
        }
    }
}

fn parse_m3u(path: &str) -> Vec<Value> {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return Vec::new(),
    };
    if meta.len() > MAX_M3U_BYTES {
        return Vec::new();
    }
    let raw = match fs::read(path) {
        Ok(b) => String::from_utf8_lossy(&b).to_string(),
        Err(_) => return Vec::new(),
    };
    let base = Path::new(path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| "/".into());
    let mut out_list = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for line in raw.lines() {
        if out_list.len() >= MAX_M3U_ENTRIES {
            break;
        }
        let mut text = line.trim().to_string();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        if text.len() > MAX_PATH_LEN || text.contains('\0') {
            continue;
        }
        if text.to_lowercase().starts_with("file://") {
            continue;
        }
        text = expand_tilde(&text);
        let candidate = if text.starts_with('/') {
            text.clone()
        } else {
            format!("{}/{}", base, text)
        };
        let candidate = abspath(&candidate);
        if !is_video(&candidate) || !Path::new(&candidate).is_file() {
            continue;
        }
        let real = match realpath(&candidate) {
            Some(r) => r,
            None => continue,
        };
        if !is_video(&real) || seen.contains(&real) || real.len() > MAX_PATH_LEN {
            continue;
        }
        seen.insert(real.clone());
        out_list.push(video_obj(&real, &candidate));
    }
    out_list
}

pub fn scan_playlists() -> Value {
    let cfg = load_config();
    let mut budget = Budget { entries: 0, videos: 0, truncated: false };
    let mut all_by_path: BTreeMap<String, Value> = BTreeMap::new();
    let mut named: Vec<(String, String, Vec<Value>)> = Vec::new();
    let mut named_ids: HashSet<String> = HashSet::new();

    let dirs: Vec<String> = cfg.get("directories").and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();

    for root in &dirs {
        if !Path::new(root).is_dir() {
            continue;
        }
        let items = scan_tree(root, &mut budget);
        let mut groups: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for (real, display) in &items {
            all_by_path.entry(real.clone()).or_insert_with(|| video_obj(real, display));
            let rel = match Path::new(display).strip_prefix(root) {
                Ok(r) => r.to_string_lossy().to_string(),
                Err(_) => continue,
            };
            let parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
            if parts.len() >= 2 {
                let sub = parts[0];
                if sub.is_empty() || sub.starts_with('.') {
                    continue;
                }
                groups.entry(sub.to_string()).or_default().push(video_obj(real, display));
            }
        }
        for (sub, mut videos) in groups {
            if videos.is_empty() {
                continue;
            }
            let sub_path = abspath(&format!("{}/{}", root, sub));
            let playlist_id = format!("folder:{}", sub_path);
            if named_ids.contains(&playlist_id) {
                continue;
            }
            named_ids.insert(playlist_id.clone());
            videos.sort_by(|a, b| {
                let an = a.get("name").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
                let bn = b.get("name").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
                an.cmp(&bn).then_with(|| {
                    a.get("path").and_then(|v| v.as_str()).unwrap_or("")
                        .cmp(b.get("path").and_then(|v| v.as_str()).unwrap_or(""))
                })
            });
            let name = truncate_chars(&sub, 128);
            named.push((playlist_id, name, videos));
        }
        let mut entries: Vec<(String, String)> = Vec::new();
        if let Ok(rd) = fs::read_dir(root) {
            for entry in rd.flatten() {
                entries.push((entry.file_name().to_string_lossy().to_string(), entry.path().to_string_lossy().to_string()));
            }
        }
        entries.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        for (name, path) in entries {
            if budget.entries > MAX_ENTRIES {
                break;
            }
            budget.entries += 1;
            if name.is_empty() || name.starts_with('.') {
                continue;
            }
            let lower = name.to_lowercase();
            if !(lower.ends_with(".m3u") || lower.ends_with(".m3u8")) {
                continue;
            }
            if !fs::metadata(&path).map(|m| m.is_file()).unwrap_or(false) {
                continue;
            }
            let m3u_path = abspath(&path);
            let playlist_id = format!("m3u:{}", m3u_path);
            if named_ids.contains(&playlist_id) {
                continue;
            }
            let videos = parse_m3u(&m3u_path);
            if videos.is_empty() {
                continue;
            }
            named_ids.insert(playlist_id.clone());
            let stem = python_splitext(&name).0;
            let name = truncate_chars(if stem.is_empty() { &name } else { &stem }, 128);
            named.push((playlist_id, name, videos));
        }
    }

    let mut all_videos: Vec<Value> = all_by_path.into_values().collect();
    all_videos.sort_by(|a, b| {
        let an = a.get("name").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
        let bn = b.get("name").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
        an.cmp(&bn).then_with(|| {
            a.get("path").and_then(|v| v.as_str()).unwrap_or("")
                .cmp(b.get("path").and_then(|v| v.as_str()).unwrap_or(""))
        })
    });
    named.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()).then_with(|| a.0.cmp(&b.0)));

    let mut playlist_list = vec![json!({"id": "all", "name": "All videos", "videos": all_videos})];
    let mut used_names: HashSet<String> = HashSet::new();
    used_names.insert("all videos".into());
    for (id, base_name, videos) in named {
        let mut name = base_name.clone();
        let mut suffix = 2;
        while used_names.contains(&name.to_lowercase()) {
            name = format!("{} ({})", base_name, suffix);
            suffix += 1;
        }
        used_names.insert(name.to_lowercase());
        playlist_list.push(json!({"id": id, "name": name, "videos": videos}));
    }

    json!({
        "playlists": playlist_list,
        "libraryDir": paths().library_dir,
        "configPath": paths().config_file,
        "directories": cfg.get("directories").cloned().unwrap_or(json!([])),
        "autoAdvance": cfg.get("autoAdvance").and_then(|v| v.as_bool()).unwrap_or(true),
        "truncated": budget.truncated,
        "videoCount": playlist_list[0].get("videos").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0),
    })
}

// ---------------------------------------------------------------- external tools

pub fn shell_command() -> String {
    let mut candidates: Vec<String> = Vec::new();
    if let Ok(omarchy) = std::env::var("OMARCHY_PATH") {
        if !omarchy.is_empty() {
            candidates.push(format!("{}/bin/omarchy-shell", omarchy));
        }
    }
    if let Some(found) = which("omarchy-shell") {
        candidates.push(found);
    }
    candidates.push("/usr/bin/omarchy-shell".into());
    for path in candidates {
        if Path::new(&path).is_file() && is_exec(Path::new(&path)) {
            return path;
        }
    }
    "omarchy-shell".into()
}

pub fn bg_set_command() -> String {
    let mut candidates: Vec<String> = Vec::new();
    if let Ok(omarchy) = std::env::var("OMARCHY_PATH") {
        if !omarchy.is_empty() {
            candidates.push(format!("{}/bin/omarchy-theme-bg-set", omarchy));
        }
    }
    if let Some(found) = which("omarchy-theme-bg-set") {
        candidates.push(found);
    }
    candidates.push("/usr/bin/omarchy-theme-bg-set".into());
    for path in candidates {
        if Path::new(&path).is_file() && is_exec(Path::new(&path)) {
            return path;
        }
    }
    "omarchy-theme-bg-set".into()
}

fn owe_binary() -> String {
    if Path::new("/usr/bin/owe").exists() { "/usr/bin/owe".into() }
    else { which("owe").unwrap_or_else(|| "owe".into()) }
}

fn pactl_binary() -> String {
    if Path::new("/usr/bin/pactl").exists() { "/usr/bin/pactl".into() }
    else { which("pactl").unwrap_or_default() }
}

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn resolve_background() -> String {
    if let Some(real) = realpath(&paths().bg_link) {
        if Path::new(&real).is_file() {
            return real;
        }
    }
    String::new()
}

fn fallback_still() -> String {
    let dir = &paths().theme_bg_dir;
    let mut entries: Vec<(String, String)> = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            entries.push((entry.file_name().to_string_lossy().to_string(), entry.path().to_string_lossy().to_string()));
        }
    }
    entries.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    for (name, path) in entries {
        if name.starts_with('.') || !is_image(&name) {
            continue;
        }
        if fs::metadata(&path).map(|m| m.is_file()).unwrap_or(false) {
            if let Some(real) = realpath(&path) {
                if Path::new(&real).is_file() && is_image(&real) {
                    return real;
                }
            }
        }
    }
    String::new()
}

fn set_background(path: &str) -> (bool, String) {
    let out = run_capture(&[bg_set_command(), path.to_string()], 25.0);
    if out.code == 0 {
        return (true, String::new());
    }
    let detail = if !out.stderr.trim().is_empty() { out.stderr } else { out.stdout };
    let line = detail.trim().lines().next().unwrap_or("").trim();
    let msg = if line.is_empty() { "background command failed".to_string() } else { truncate_chars(line, 200) };
    (false, msg)
}

fn owe_action(args: &[&str]) -> Capture {
    let mut argv = vec![owe_binary()];
    argv.extend(args.iter().map(|s| s.to_string()));
    run_capture(&argv, 4.0)
}

pub fn mute_impl(muted: bool, basename: &str) -> Value {
    let pactl = pactl_binary();
    if pactl.is_empty() {
        return json!({"ok": false, "count": 0, "error": "pactl not found"});
    }
    if basename.is_empty() {
        return json!({"ok": true, "count": 0});
    }
    let result = run_capture(&[pactl.clone(), "-f".into(), "json".into(), "list".into(), "sink-inputs".into()], 4.0);
    if result.code != 0 || result.stdout.trim().is_empty() {
        return json!({"ok": false, "count": 0, "error": "cannot list audio streams"});
    }
    let parsed: Value = match serde_json::from_str(&result.stdout) {
        Ok(v) => v,
        Err(_) => return json!({"ok": false, "count": 0, "error": "invalid audio stream list"}),
    };
    let items = match parsed.as_array() {
        Some(a) => a.clone(),
        None => Vec::new(),
    };
    let mut count = 0;
    let exact = format!("{} - mpv", basename);
    let prefix = format!("{} - ", basename);
    for item in items {
        let props = match item.get("properties").and_then(|v| v.as_object()) {
            Some(p) => p,
            None => continue,
        };
        if props.get("application.name").and_then(|v| v.as_str()) != Some("mpv") {
            continue;
        }
        let media = match props.get("media.name").and_then(|v| v.as_str()) {
            Some(m) => m,
            None => continue,
        };
        if media != exact && !media.starts_with(&prefix) {
            continue;
        }
        let index = match item.get("index").and_then(|v| v.as_i64()) {
            Some(i) => i,
            None => continue,
        };
        let r = run_capture(&[
            pactl.clone(), "set-sink-input-mute".into(), index.to_string(), if muted { "1".into() } else { "0".into() },
        ], 3.0);
        if r.code == 0 {
            count += 1;
        }
    }
    json!({"ok": true, "count": count})
}

fn stream_helper() -> String {
    let candidate = format!("{}/stream", paths().bin_dir);
    if Path::new(&candidate).is_file() {
        candidate
    } else {
        String::new()
    }
}

fn stop_stream() {
    let helper = stream_helper();
    if helper.is_empty() {
        return;
    }
    let _ = run_capture(&[helper, "stop".into()], 8.0);
}

pub fn restore_background() -> Value {
    stop_stream();
    let mut state = load_state();
    let mut target = state.get("previousBackground").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if target.is_empty() || !Path::new(&target).is_file() {
        target = fallback_still();
    }
    if target.is_empty() {
        return json!({"ok": false, "error": "no wallpaper to restore"});
    }
    let (ok, detail) = set_background(&target);
    if !ok {
        let r = owe_action(&["set", &target]);
        if r.code != 0 {
            return json!({"ok": false, "error": if detail.is_empty() { "could not restore wallpaper".to_string() } else { detail }});
        }
    }
    owe_action(&["resume"]);
    let video = state.get("video").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if !video.is_empty() {
        mute_impl(false, &basename(&video));
    }
    state.insert("enabled".into(), json!(false));
    state.insert("paused".into(), json!(false));
    let _ = write_state_result(&state);
    json!({"ok": true, "background": target})
}

// ---------------------------------------------------------------- commands

fn cmd_state() -> i32 {
    out_json(&Value::Object(load_state()));
    0
}

fn cmd_set(args: &[String]) -> i32 {
    if args.len() < 2 || args.len() % 2 != 0 {
        err_json("set needs key value pairs");
        return 1;
    }
    let mut state = load_state();
    let mut i = 0;
    while i < args.len() {
        let key = &args[i];
        let raw = &args[i + 1];
        if STATE_BOOL_KEYS.contains(&key.as_str()) {
            match raw.to_lowercase().as_str() {
                "true" | "1" | "yes" | "on" => state.insert(key.clone(), json!(true)),
                "false" | "0" | "no" | "off" => state.insert(key.clone(), json!(false)),
                _ => {
                    err_json(&format!("invalid boolean for {}", key));
                    return 1;
                }
            };
        } else if STATE_STRING_KEYS.contains(&key.as_str()) {
            if raw.contains('\0') || raw.len() > MAX_PATH_LEN {
                err_json(&format!("invalid value for {}", key));
                return 1;
            }
            state.insert(key.clone(), json!(raw));
        } else {
            err_json("unknown state key");
            return 1;
        }
        i += 2;
    }
    if state.get("playlist").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        state.insert("playlist".into(), json!("all"));
    }
    if let Err(e) = write_state_result(&state) {
        err_json(&truncate_chars(&e.to_string(), 120));
        return 1;
    }
    out_json(&Value::Object(state));
    0
}

fn cmd_save_previous() -> i32 {
    let current = resolve_background();
    let mut state = load_state();
    if !current.is_empty() {
        state.insert("previousBackground".into(), json!(current));
        let _ = write_state_result(&state);
        out_json(&json!({"ok": true, "previousBackground": current}));
    } else {
        let prev = state.get("previousBackground").cloned().unwrap_or(json!(""));
        out_json(&json!({"ok": false, "previousBackground": prev}));
    }
    0
}

fn cmd_set_bg(args: &[String]) -> i32 {
    if args.len() != 1 {
        err_json("set-bg needs a path");
        return 1;
    }
    let path = &args[0];
    if !path.starts_with('/') || path.contains('\0') || path.len() > MAX_PATH_LEN {
        err_json("invalid path");
        return 1;
    }
    if !Path::new(path).is_file() || !(is_video(path) || is_image(path)) {
        err_json("file is not a video or image");
        return 1;
    }
    let (ok, detail) = set_background(path);
    out_json(&json!({"ok": ok, "error": detail}));
    if ok { 0 } else { 1 }
}

fn cmd_show_still() -> i32 {
    let state = load_state();
    let mut target = state.get("previousBackground").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if target.is_empty() || !Path::new(&target).is_file() {
        target = fallback_still();
    }
    if target.is_empty() {
        err_json("no wallpaper to restore");
        return 1;
    }
    stop_stream();
    let (ok, detail) = set_background(&target);
    if !ok {
        out_json(&json!({"ok": false, "error": if detail.is_empty() { "could not restore wallpaper".to_string() } else { detail }}));
        return 1;
    }
    owe_action(&["resume"]);
    out_json(&json!({"ok": true, "background": target}));
    0
}

fn cmd_restore() -> i32 {
    let result = restore_background();
    let ok = result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    out_json(&result);
    if ok { 0 } else { 1 }
}

fn cmd_mute(args: &[String]) -> i32 {
    if args.is_empty() || (args[0] != "0" && args[0] != "1") {
        out_json(&json!({"ok": false, "count": 0, "error": "mute needs 0 or 1"}));
        return 1;
    }
    let muted = args[0] == "1";
    let mut base = if args.len() > 1 { args[1].clone() } else { String::new() };
    if !base.is_empty() && (base.contains('/') || base.contains('\0')) {
        base = basename(&base);
    }
    out_json(&mute_impl(muted, &base));
    0
}

fn cmd_scan() -> i32 {
    out_json(&scan_playlists());
    0
}

fn cmd_cleanup(args: &[String]) -> i32 {
    let plugin_id = args.first().map(|s| s.as_str()).unwrap_or("mayank.videobg");
    let state = load_state();
    if !state.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false) {
        stop_stream();
        return 0;
    }
    let shell = shell_command();
    let deadline = Instant::now() + Duration::from_secs_f64(12.0);
    while Instant::now() < deadline {
        thread::sleep(Duration::from_secs_f64(2.0));
        let state = load_state();
        if !state.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false) {
            return 0;
        }
        let result = run_capture(&[shell.clone(), "shell".into(), "listPlugins".into()], 3.0);
        if result.code != 0 || result.stdout.trim().is_empty() {
            continue;
        }
        let plugins: Value = match serde_json::from_str(&result.stdout) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let list = match plugins.as_array() {
            Some(a) => a,
            None => continue,
        };
        let mut found: Option<&Value> = None;
        for item in list {
            if item.get("id").and_then(|v| v.as_str()) == Some(plugin_id) {
                found = Some(item);
                break;
            }
        }
        if let Some(item) = found {
            if item.get("enabled").and_then(|v| v.as_bool()) == Some(true) {
                return 0;
            }
        }
        restore_background();
        return 0;
    }
    0
}

pub fn main(args: &[String]) -> i32 {
    if args.is_empty() {
        err_json("missing command");
        return 1;
    }
    let cmd = args[0].as_str();
    let rest = &args[1..];
    let code = match cmd {
        "state" => cmd_state(),
        "set" => cmd_set(rest),
        "save-previous" => cmd_save_previous(),
        "set-bg" => cmd_set_bg(rest),
        "show-still" => cmd_show_still(),
        "restore" => cmd_restore(),
        "mute" => cmd_mute(rest),
        "scan" => cmd_scan(),
        "cleanup" => cmd_cleanup(rest),
        _ => {
            err_json("unknown command");
            1
        }
    };
    code
}

// silence unused import warning for PermissionsExt on some builds
#[allow(dead_code)]
fn _perm_mode(path: &Path) -> u32 {
    fs::metadata(path).map(|m| m.permissions().mode()).unwrap_or(0)
}
#[allow(dead_code)]
fn _unused_hashmap(_: HashMap<String, String>) {}
