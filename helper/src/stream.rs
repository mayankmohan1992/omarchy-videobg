use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::util::*;

const QUALITY_HEIGHTS: [&str; 5] = ["360p", "480p", "720p", "1080p", "2160p"];
const START_TIMEOUT: f64 = 14.0;
const URL_CACHE_LIMIT: usize = 80;
const URL_MIN_VALID_SECONDS: i64 = 60;
const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/157.0.0.0 Safari/537.36";
const WARM_ATTEMPTS: usize = 90;
const WARM_DELAY: f64 = 0.12;
const WARM_DEADLINE: f64 = 7.0;
const AUDIO_RETRY_DEADLINE: f64 = 4.0;
const START_ATTEMPTS: usize = 3;

const DEFAULT_HEADERS: [(&str, &str); 4] = [
    ("User-Agent", DEFAULT_UA),
    ("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"),
    ("Accept-Language", "en-us,en;q=0.5"),
    ("Sec-Fetch-Mode", "navigate"),
];
const SKIP_HEADERS: [&str; 7] = ["accept-encoding", "host", "range", "content-length", "connection", "cookie", "origin"];

fn ensure_dirs() {
    ensure_dir(&paths().state_dir);
}

fn clean_error(value: &str) -> String {
    clean_raw(value, 200)
}

fn load_config() -> (String, u64) {
    let p = paths();
    let data = read_json_obj(&p.config_file);
    let mut quality = data.get("youtubeQuality").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if !QUALITY_HEIGHTS.contains(&quality.as_str()) {
        quality = "720p".into();
    }
    let cache_mb = if data.contains_key("streamCacheMb") { value_int(data.get("streamCacheMb")).clamp(8, 2048) as u64 } else { 16 };
    (quality, cache_mb)
}

fn ytdl_format(quality: &str) -> String {
    let height: i64 = quality.trim_end_matches('p').parse().unwrap_or(720);
    format!(
        "bestvideo[height<={h}][ext=mp4][vcodec^=avc1]+bestaudio[ext=m4a]/bestvideo[height<={h}]+bestaudio/best[height<={h}]/best",
        h = height
    )
}

fn yt_dlp_binary() -> String {
    if Path::new("/usr/bin/yt-dlp").exists() {
        "/usr/bin/yt-dlp".into()
    } else {
        which("yt-dlp").unwrap_or_else(|| "yt-dlp".into())
    }
}

fn curl_binary() -> String {
    if Path::new("/usr/bin/curl").exists() {
        "/usr/bin/curl".into()
    } else {
        which("curl").unwrap_or_default()
    }
}

fn nvpaper_binary() -> String {
    format!("{}/nvpaper", paths().bin_dir)
}

fn renderer_config() -> (String, String) {
    let data = read_json_obj(&paths().config_file);
    let renderer = data
        .get("streamRenderer")
        .and_then(|v| v.as_str())
        .unwrap_or("nvpaper")
        .trim()
        .to_ascii_lowercase();
    let gpu = data
        .get("rendererGpu")
        .and_then(|v| v.as_str())
        .unwrap_or("amd")
        .trim()
        .to_string();
    let renderer = if renderer == "mpvpaper" { "mpvpaper".to_string() } else { "nvpaper".to_string() };
    let gpu = if gpu.is_empty() { "amd".to_string() } else { gpu };
    (renderer, gpu)
}

fn use_nvpaper() -> bool {
    renderer_config().0 == "nvpaper" && is_exec(Path::new(&nvpaper_binary()))
}

fn valid_media_url(url: &str) -> bool {
    if !url.starts_with("https://") || url.len() > 8192 {
        return false;
    }
    if url.chars().any(|ch| ch <= '\u{20}' || ch == '\u{7f}') {
        return false;
    }
    match url_host(url) {
        Some(host) => host == "googlevideo.com" || host.ends_with(".googlevideo.com"),
        None => false,
    }
}

fn url_expiry(url: &str, fallback: i64) -> i64 {
    if let Some((_, _, query)) = parse_url_parts(url) {
        if let Some(v) = query_value(&query, "expire").and_then(|x| x.trim().parse::<i64>().ok()) {
            if v > 0 {
                return v;
            }
        }
    }
    fallback
}

pub fn clean_headers(raw: Option<&Value>) -> Map<String, Value> {
    let mut headers = Map::new();
    if let Some(Value::Object(obj)) = raw {
        for (name, value) in obj.iter() {
            let value = match value.as_str() {
                Some(v) => v,
                None => continue,
            };
            let name = name.trim().to_string();
            let value = value.trim().to_string();
            if name.is_empty() || value.is_empty() || name.len() > 64 || value.len() > 512 {
                continue;
            }
            if name.contains('\r') || name.contains('\n') || name.contains(':') {
                continue;
            }
            if value.contains('\r') || value.contains('\n') || value.contains('"') || value.contains('\\') {
                continue;
            }
            if SKIP_HEADERS.contains(&name.to_lowercase().as_str()) {
                continue;
            }
            headers.insert(name, json!(value));
            if headers.len() >= 12 {
                break;
            }
        }
    }
    if !headers.keys().any(|k| k == "User-Agent") {
        headers.insert("User-Agent".into(), json!(DEFAULT_UA));
    }
    for (name, value) in DEFAULT_HEADERS {
        if !headers.keys().any(|k| k == name) {
            headers.insert(name.into(), json!(value));
        }
    }
    headers
}

fn header_pairs(headers: &Map<String, Value>) -> Vec<(String, String)> {
    headers
        .iter()
        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
        .collect()
}

fn header_string(headers: &Map<String, Value>, key: &str) -> String {
    headers.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

fn warm_url(url: &str, headers: &Map<String, Value>, deadline: f64) -> String {
    if !valid_media_url(url) {
        return "rejected".into();
    }
    let curl = curl_binary();
    if curl.is_empty() {
        return "ok".into();
    }
    let safe = clean_headers(Some(&Value::Object(headers.clone())));
    let mut base: Vec<String> = vec![
        curl,
        "-sS".into(),
        "-o".into(),
        "/dev/null".into(),
        "-w".into(),
        "%{http_code}".into(),
        "--max-filesize".into(),
        "65536".into(),
        "-r".into(),
        "0-1023".into(),
        "-A".into(),
        header_string(&safe, "User-Agent"),
    ];
    for (name, value) in header_pairs(&safe) {
        if name.eq_ignore_ascii_case("user-agent") || name.eq_ignore_ascii_case("accept-encoding") {
            continue;
        }
        base.push("-H".into());
        base.push(format!("{}: {}", name, value));
    }
    let started = Instant::now();
    let mut saw_reject = false;
    for attempt in 0..WARM_ATTEMPTS {
        let elapsed = started.elapsed().as_secs_f64();
        let remaining = deadline - elapsed;
        if remaining <= 0.05 {
            break;
        }
        let per_request = remaining.min(1.2);
        let mut argv = base.clone();
        argv.push("--max-time".into());
        argv.push(format!("{:.2}", per_request));
        argv.push(url.to_string());
        let code = match run_capture(&argv, per_request + 0.5) {
            cap if cap.code == 0 || cap.code == 28 => cap.stdout.trim().to_string(),
            _ => String::new(),
        };
        if code == "200" || code == "206" {
            return "ok".into();
        }
        if !code.is_empty() && !matches!(code.as_str(), "000" | "408" | "429" | "500" | "502" | "503" | "504") {
            if code == "403" {
                saw_reject = true;
            } else {
                return "rejected".into();
            }
        }
        if attempt + 1 < WARM_ATTEMPTS {
            let left = deadline - started.elapsed().as_secs_f64();
            if left <= 0.05 {
                break;
            }
            thread::sleep(Duration::from_secs_f64(WARM_DELAY.min(left)));
        }
    }
    if saw_reject { "rejected".into() } else { "unknown".into() }
}

// ---------------------------------------------------------------- URL cache

fn load_url_cache() -> Map<String, Value> {
    let data = read_json_obj(&paths().url_cache_file);
    let entries = match data.get("entries").and_then(|v| v.as_object()) {
        Some(e) => e,
        None => return Map::new(),
    };
    let mut out = Map::new();
    for (vid, entry) in entries.iter() {
        if !is_video_id(vid) || !entry.is_object() {
            continue;
        }
        let video_url = entry.get("videoUrl").and_then(|v| v.as_str()).unwrap_or("");
        if !valid_media_url(video_url) {
            continue;
        }
        let audio_url = entry.get("audioUrl").and_then(|v| v.as_str()).unwrap_or("");
        let audio_url = if !audio_url.is_empty() && valid_media_url(audio_url) { audio_url } else { "" };
        let expires_at = entry.get("expiresAt").and_then(|v| v.as_f64());
        let resolved_at = entry.get("resolvedAt").and_then(|v| v.as_f64());
        let (expires_at, resolved_at) = match (expires_at, resolved_at) {
            (Some(e), Some(r)) => (e as i64, r as i64),
            _ => continue,
        };
        out.insert(
            vid.clone(),
            json!({
                "videoUrl": video_url,
                "audioUrl": audio_url,
                "expiresAt": expires_at,
                "resolvedAt": resolved_at,
                "headers": Value::Object(clean_headers(entry.get("headers"))),
                "warm": entry.get("warm").and_then(|v| v.as_bool()) == Some(true),
                "audioWarm": entry.get("audioWarm").and_then(|v| v.as_bool()) == Some(true),
            }),
        );
    }
    out
}

fn save_url_cache_locked(entries: &Map<String, Value>) {
    ensure_dir(&paths().runtime_dir);
    let now = now_s();
    let mut kept: Map<String, Value> = Map::new();
    let mut ordered: Vec<(String, i64, Value)> = Vec::new();
    for (k, v) in entries.iter() {
        if !v.is_object() {
            continue;
        }
        let expires = value_int(v.get("expiresAt"));
        if expires > now {
            ordered.push((k.clone(), value_int(v.get("resolvedAt")), v.clone()));
        }
    }
    if ordered.len() > URL_CACHE_LIMIT {
        ordered.sort_by(|a, b| b.1.cmp(&a.1));
        ordered.truncate(URL_CACHE_LIMIT);
    }
    for (k, _, v) in ordered {
        kept.insert(k, v);
    }
    let _ = write_json_atomic(&paths().url_cache_file, &json!({"version": 1, "entries": Value::Object(kept)}));
}

fn cache_urls(vid: &str) -> Option<Value> {
    ensure_dir(&paths().runtime_dir);
    let lock = match FileLock::open(&paths().url_lock_file) {
        Ok(l) => l,
        Err(_) => return None,
    };
    lock.lock_shared();
    let entries = load_url_cache();
    lock.unlock();
    let entry = entries.get(vid)?.clone();
    if value_int(entry.get("expiresAt")) - now_s() < URL_MIN_VALID_SECONDS {
        return None;
    }
    Some(entry)
}

fn store_urls(vid: &str, video_url: &str, audio_url: &str, expires_at: i64, headers: &Map<String, Value>, warm: bool) {
    let now = now_s();
    if expires_at - now < URL_MIN_VALID_SECONDS {
        return;
    }
    let lock = match FileLock::open(&paths().url_lock_file) {
        Ok(l) => l,
        Err(_) => return,
    };
    lock.lock_exclusive();
    let mut entries = load_url_cache();
    entries.insert(
        vid.to_string(),
        json!({
            "videoUrl": video_url,
            "audioUrl": audio_url,
            "expiresAt": expires_at,
            "resolvedAt": now,
            "headers": Value::Object(clean_headers(Some(&Value::Object(headers.clone())))),
            "warm": warm,
            "audioWarm": false,
        }),
    );
    save_url_cache_locked(&entries);
    lock.unlock();
}

fn mark_url_warm(vid: &str, video_url: &str, headers: Option<&Map<String, Value>>, audio_warm: bool) {
    let lock = match FileLock::open(&paths().url_lock_file) {
        Ok(l) => l,
        Err(_) => return,
    };
    lock.lock_exclusive();
    let mut entries = load_url_cache();
    if let Some(entry) = entries.get_mut(vid) {
        let same = entry.get("videoUrl").and_then(|v| v.as_str()) == Some(video_url);
        let valid = value_int(entry.get("expiresAt")) - now_s() >= URL_MIN_VALID_SECONDS;
        if same && valid {
            if let Some(obj) = entry.as_object_mut() {
                if let Some(h) = headers {
                    obj.insert("headers".into(), Value::Object(clean_headers(Some(&Value::Object(h.clone())))));
                }
                obj.insert("warm".into(), json!(true));
                let has_audio = obj.get("audioUrl").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false);
                if has_audio {
                    let was = obj.get("audioWarm").and_then(|v| v.as_bool()) == Some(true);
                    obj.insert("audioWarm".into(), json!(was || audio_warm));
                } else {
                    obj.insert("audioWarm".into(), json!(true));
                }
            }
        }
    }
    save_url_cache_locked(&entries);
    lock.unlock();
}

fn drop_url_cache(vid: &str) {
    let lock = match FileLock::open(&paths().url_lock_file) {
        Ok(l) => l,
        Err(_) => return,
    };
    lock.lock_exclusive();
    let mut entries = load_url_cache();
    if entries.remove(vid).is_some() {
        save_url_cache_locked(&entries);
    }
    lock.unlock();
}

// ---------------------------------------------------------------- resolve

fn resolve_urls(vid: &str, force: bool) -> Result<Value, String> {
    if !is_video_id(vid) {
        return Err("invalid video id".into());
    }
    if !force {
        if let Some(cached) = cache_urls(vid) {
            return Ok(cached);
        }
    }
    let ytdlp = yt_dlp_binary();
    if !Path::new(&ytdlp).is_file() && which(&ytdlp).is_none() {
        return Err("yt-dlp is not installed".into());
    }
    ensure_dir(&paths().resolve_lock_dir);
    let lock_path = format!("{}/{}.lock", paths().resolve_lock_dir, vid);
    let lockf = FileLock::open(&lock_path).ok();
    if let Some(l) = &lockf {
        l.lock_exclusive();
    }
    if !force {
        if let Some(cached) = cache_urls(vid) {
            if let Some(l) = &lockf {
                l.unlock();
            }
            return Ok(cached);
        }
    }
    let (quality, _) = load_config();
    let url = format!("https://www.youtube.com/watch?v={}", vid);
    let result = run_capture(
        &[
            ytdlp,
            "--no-warnings".into(),
            "-j".into(),
            "-f".into(),
            ytdl_format(&quality),
            url,
        ],
        20.0,
    );
    if let Some(l) = &lockf {
        l.unlock();
    }
    if result.code == 124 {
        return Err("stream lookup timed out".into());
    }
    if result.code != 0 {
        let stderr = result.stderr.trim().to_string();
        let last = stderr.lines().last().map(clean_error).unwrap_or_default();
        return Err(if last.is_empty() { "yt-dlp failed".into() } else { last });
    }
    let data: Value = match serde_json::from_str::<Value>(&result.stdout) {
        Ok(v) if v.is_object() => v,
        _ => return Err("invalid stream metadata".into()),
    };
    let mut video_url = String::new();
    let mut audio_url = String::new();
    let mut raw_headers: Option<Value> = None;
    if let Some(requested) = data.get("requested_formats").and_then(|v| v.as_array()) {
        if !requested.is_empty() {
            for fmt in requested {
                if !fmt.is_object() {
                    continue;
                }
                let u = fmt.get("url").and_then(|v| v.as_str()).unwrap_or("");
                if !valid_media_url(u) {
                    continue;
                }
                let vcodec = fmt.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none").to_lowercase();
                let acodec = fmt.get("acodec").and_then(|v| v.as_str()).unwrap_or("none").to_lowercase();
                if video_url.is_empty() && vcodec != "none" {
                    video_url = u.to_string();
                    if let Some(h) = fmt.get("http_headers").filter(|v| v.is_object()) {
                        raw_headers = Some(h.clone());
                    }
                } else if audio_url.is_empty() && acodec != "none" {
                    audio_url = u.to_string();
                    if raw_headers.is_none() {
                        if let Some(h) = fmt.get("http_headers").filter(|v| v.is_object()) {
                            raw_headers = Some(h.clone());
                        }
                    }
                }
            }
            if video_url.is_empty() {
                for fmt in requested {
                    if let Some(u) = fmt.get("url").and_then(|v| v.as_str()) {
                        if valid_media_url(u) {
                            video_url = u.to_string();
                            if let Some(h) = fmt.get("http_headers").filter(|v| v.is_object()) {
                                raw_headers = Some(h.clone());
                            }
                            break;
                        }
                    }
                }
            }
        } else {
            if let Some(single) = data.get("url").and_then(|v| v.as_str()) {
                if valid_media_url(single) {
                    video_url = single.to_string();
                }
            }
            if let Some(h) = data.get("http_headers").filter(|v| v.is_object()) {
                raw_headers = Some(h.clone());
            }
        }
    } else {
        if let Some(single) = data.get("url").and_then(|v| v.as_str()) {
            if valid_media_url(single) {
                video_url = single.to_string();
            }
        }
        if let Some(h) = data.get("http_headers").filter(|v| v.is_object()) {
            raw_headers = Some(h.clone());
        }
    }
    if video_url.is_empty() {
        return Err("no playable stream URL returned".into());
    }
    let headers = clean_headers(raw_headers.as_ref());
    let fallback_expiry = now_s() + 1800;
    let mut expires_at = url_expiry(&video_url, fallback_expiry);
    if !audio_url.is_empty() {
        expires_at = expires_at.min(url_expiry(&audio_url, fallback_expiry));
    }
    if audio_url == video_url {
        audio_url.clear();
    }
    let entry = json!({
        "videoUrl": video_url,
        "audioUrl": audio_url,
        "expiresAt": expires_at,
        "resolvedAt": now_s(),
        "headers": Value::Object(headers.clone()),
        "warm": false,
        "audioWarm": false,
    });
    store_urls(vid, &video_url, &audio_url, expires_at, &headers, false);
    Ok(entry)
}

fn prepare_entry(vid: &str, entry: &mut Value) -> String {
    if !entry.is_object() {
        return "rejected".into();
    }
    let headers = clean_headers(entry.get("headers"));
    let video_url = entry.get("videoUrl").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let audio_url = entry.get("audioUrl").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let need_video = entry.get("warm").and_then(|v| v.as_bool()) != Some(true);
    let need_audio = !audio_url.is_empty() && entry.get("audioWarm").and_then(|v| v.as_bool()) != Some(true);
    if !need_video && !need_audio {
        return "ok".into();
    }
    let outcomes: Vec<(String, String)> = thread::scope(|scope| {
        let mut handles = Vec::new();
        if need_video {
            let h = headers.clone();
            let u = video_url.clone();
            handles.push(scope.spawn(move || ("video".to_string(), warm_url(&u, &h, WARM_DEADLINE))));
        }
        if need_audio {
            let h = headers.clone();
            let u = audio_url.clone();
            handles.push(scope.spawn(move || ("audio".to_string(), warm_url(&u, &h, WARM_DEADLINE))));
        }
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    let mut video_out = if need_video { "rejected".to_string() } else { "ok".to_string() };
    let mut audio_out = if need_audio { "rejected".to_string() } else { "ok".to_string() };
    for (kind, out) in outcomes {
        if kind == "video" {
            video_out = out;
        } else {
            audio_out = out;
        }
    }
    if video_out != "ok" {
        return video_out;
    }
    if let Some(obj) = entry.as_object_mut() {
        obj.insert("headers".into(), Value::Object(headers.clone()));
        obj.insert("warm".into(), json!(true));
        obj.insert("audioWarm".into(), json!(if audio_url.is_empty() { true } else { audio_out == "ok" }));
    }
    mark_url_warm(vid, &video_url, Some(&headers), audio_out == "ok");
    "ok".into()
}

// ---------------------------------------------------------------- mpv IPC & renderer

fn pid_read() -> i32 {
    fs::read_to_string(&paths().pidfile).ok().and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(0)
}

fn pid_write(pid: i32) {
    ensure_dirs();
    let _ = fs::write(&paths().pidfile, pid.to_string());
}

fn pid_remove() {
    let _ = fs::remove_file(&paths().pidfile);
}

fn process_args(pid: i32) -> Vec<String> {
    if pid <= 1 {
        return Vec::new();
    }
    match fs::read(format!("/proc/{}/cmdline", pid)) {
        Ok(raw) => raw
            .split(|b| *b == 0)
            .map(|s| String::from_utf8_lossy(s).to_string())
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn is_nvpaper_process(pid: i32) -> bool {
    let bin = nvpaper_binary();
    process_args(pid)
        .iter()
        .any(|arg| arg.contains(&bin) || basename(arg) == "nvpaper")
}

pub fn is_our_process(pid: i32) -> bool {
    if pid <= 1 {
        return false;
    }
    let mpvpaper = paths().mpvpaper.clone();
    process_args(pid)
        .iter()
        .any(|arg| arg.contains(&mpvpaper) || basename(arg) == "mpvpaper" || arg.contains(&nvpaper_binary()) || basename(arg) == "nvpaper")
}

fn kill_stream() {
    let pid = pid_read();
    if is_our_process(pid) {
        kill_child_tree(pid, libc::SIGTERM);
        let deadline = Instant::now() + Duration::from_secs_f64(1.5);
        while Instant::now() < deadline {
            if !is_our_process(pid) {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        if is_our_process(pid) {
            kill_child_tree(pid, libc::SIGKILL);
        }
    }
    pid_remove();
    let _ = fs::remove_file(&paths().socket);
    let _ = fs::remove_file(&paths().current_file);
}

fn mpv_batch(commands: &[Value], timeout_s: f64) -> Vec<Option<Value>> {
    let n = commands.len();
    let mut results: Vec<Option<Value>> = vec![None; n];
    if commands.is_empty() {
        return results;
    }
    let mut stream = match UnixStream::connect(&paths().socket) {
        Ok(s) => s,
        Err(_) => return results,
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs_f64(timeout_s)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs_f64(timeout_s)));
    let mut payload = String::new();
    for (i, cmd) in commands.iter().enumerate() {
        let line = json!({"command": cmd, "request_id": i + 1});
        payload.push_str(&serde_json::to_string(&line).unwrap_or_default());
        payload.push('\n');
    }
    if stream.write_all(payload.as_bytes()).is_err() {
        return results;
    }
    let deadline = Instant::now() + Duration::from_secs_f64(timeout_s);
    let mut found = 0usize;
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 65536];
    while found < n && Instant::now() < deadline {
        let read_res = stream.read(&mut chunk);
        let size = match read_res {
            Ok(0) => break,
            Ok(k) => k,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => break,
            Err(_) => break,
        };
        buffer.extend_from_slice(&chunk[..size]);
        while let Some(pos) = buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buffer.drain(..=pos).collect();
            let text = String::from_utf8_lossy(&line[..line.len().saturating_sub(1)]).trim().to_string();
            if text.is_empty() {
                continue;
            }
            if let Ok(item) = serde_json::from_str::<Value>(&text) {
                if let Some(rid) = item.get("request_id").and_then(|v| v.as_i64()) {
                    if rid >= 1 && (rid as usize) <= n {
                        results[(rid as usize) - 1] = Some(item);
                        found += 1;
                    }
                }
            }
        }
    }
    results
}

fn cmd_get(prop: &str) -> Value {
    json!(["get_property", prop])
}

fn cmd_set_json(prop: &str, value: Value) -> Value {
    json!(["set_property", prop, value])
}

fn cmd_command(args: Vec<Value>) -> Value {
    Value::Array(args)
}

fn mpv_get(prop: &str) -> Option<Value> {
    let res = mpv_batch(&[cmd_get(prop)], 0.8).into_iter().next().flatten()?;
    if res.get("error").and_then(|v| v.as_str()) == Some("success") {
        res.get("data").cloned()
    } else {
        None
    }
}

fn mpv_set(prop: &str, value: Value) -> bool {
    let res = mpv_batch(&[cmd_set_json(prop, value)], 0.8).into_iter().next().flatten();
    matches!(res.and_then(|r| r.get("error").cloned()), Some(Value::String(s)) if s == "success")
}

fn mpv_command(args: Vec<Value>) -> bool {
    let res = mpv_batch(&[cmd_command(args)], 0.8).into_iter().next().flatten();
    matches!(res.and_then(|r| r.get("error").cloned()), Some(Value::String(s)) if s == "success")
}

fn read_current() -> String {
    let data = read_json_obj(&paths().current_file);
    match data.get("videoId").and_then(|v| v.as_str()) {
        Some(vid) if is_video_id(vid) => vid.to_string(),
        _ => String::new(),
    }
}

fn write_current(video_id: &str) {
    ensure_dirs();
    let _ = write_json_atomic(
        &paths().current_file,
        &json!({
            "videoId": video_id,
            "url": format!("https://www.youtube.com/watch?v={}", video_id),
            "updatedAt": now_ms(),
        }),
    );
}

fn write_current_local(path: &str) {
    ensure_dirs();
    let _ = write_json_atomic(
        &paths().current_file,
        &json!({
            "videoId": "",
            "path": path,
            "url": "",
            "updatedAt": now_ms(),
        }),
    );
}

fn video_id_from_path(path: &str) -> String {
    // find [?&]v=ID followed by &, # or end
    let bytes = path.as_bytes();
    let mut i = 0usize;
    while i + 2 < bytes.len() {
        if (bytes[i] == b'?' || bytes[i] == b'&') && bytes[i + 1] == b'v' && bytes[i + 2] == b'=' {
            let start = i + 3;
            let rest = &path[start..];
            let end = rest.find(|c: char| c == '&' || c == '#').unwrap_or(rest.len());
            let cand = &rest[..end];
            if is_video_id(cand) {
                return cand.to_string();
            }
        }
        i += 1;
    }
    String::new()
}

fn background_path() -> String {
    if let Some(real) = realpath(&paths().bg_link) {
        if Path::new(&real).is_file() {
            return real;
        }
    }
    String::new()
}

fn log_tail(lines: usize) -> String {
    let content = match fs::read_to_string(&paths().logfile) {
        Ok(c) => c,
        Err(_) => return String::new(),
    };
    let cleaned: Vec<String> = content
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| strip_ansi(l).trim().to_string())
        .collect();
    let tail: Vec<String> = cleaned.into_iter().rev().take(lines).collect::<Vec<_>>().into_iter().rev().collect();
    truncate_chars(&tail.join(" | "), 200)
}

fn strip_ansi(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(n) = chars.next() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

struct Snap {
    ipc: bool,
    path: String,
    time_pos: f64,
    duration: f64,
    paused: bool,
    muted: bool,
}

fn num_f64(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(-1.0),
        _ => -1.0,
    }
}

fn snapshot_state() -> Snap {
    let res = mpv_batch(
        &[
            cmd_get("path"),
            cmd_get("time-pos"),
            cmd_get("duration"),
            cmd_get("pause"),
            cmd_get("mute"),
        ],
        0.8,
    );
    let mut ipc_ok = false;
    let mut vals: Vec<Option<Value>> = Vec::with_capacity(5);
    for item in res {
        match item {
            Some(ref obj) if obj.get("error").and_then(|v| v.as_str()) == Some("success") => {
                ipc_ok = true;
                vals.push(obj.get("data").cloned());
            }
            _ => vals.push(None),
        }
    }
    while vals.len() < 5 {
        vals.push(None);
    }
    let path = vals[0].as_ref().and_then(|v| v.as_str()).unwrap_or("").to_string();
    let time_pos = match vals[1] {
        Some(Value::Number(_)) => num_f64(vals[1].as_ref()),
        _ => -1.0,
    };
    let duration = match vals[2] {
        Some(Value::Number(_)) => num_f64(vals[2].as_ref()),
        _ => -1.0,
    };
    let paused = vals[3].as_ref().and_then(|v| v.as_bool()).unwrap_or(false);
    let muted = vals[4].as_ref().and_then(|v| v.as_bool()).unwrap_or(true);
    Snap { ipc: ipc_ok, path, time_pos, duration, paused, muted }
}

fn cmd_status() -> i32 {
    let pid = pid_read();
    let alive = is_our_process(pid);
    if !alive {
        pid_remove();
        let _ = fs::remove_file(&paths().socket);
        out_json(&json!({
            "ok": true,
            "running": false,
            "ipc": false,
            "pid": 0,
            "videoId": "",
            "path": "",
            "time_pos": -1.0,
            "duration": -1.0,
            "paused": false,
            "muted": true,
            "background": background_path(),
        }));
        return 0;
    }
    let snap = snapshot_state();
    let mut video_id = read_current();
    if video_id.is_empty() {
        video_id = video_id_from_path(&snap.path);
    }
    out_json(&json!({
        "ok": true,
        "running": true,
        "ipc": snap.ipc,
        "pid": pid,
        "videoId": video_id,
        "path": snap.path,
        "time_pos": snap.time_pos,
        "duration": snap.duration,
        "paused": snap.paused,
        "muted": snap.muted,
        "background": background_path(),
    }));
    0
}

fn wait_loaded(url: &str, pid: i32, timeout_s: f64, check_path: bool) -> (bool, String) {
    let deadline = Instant::now() + Duration::from_secs_f64(timeout_s);
    while Instant::now() < deadline {
        if !is_our_process(pid) {
            let tail = log_tail(3);
            return (false, if tail.is_empty() { "mpvpaper exited".into() } else { tail });
        }
        if Path::new(&paths().socket).exists() {
            let snap = snapshot_state();
            if snap.ipc && (!check_path || snap.path == url) {
                if snap.duration > 0.0 || snap.time_pos >= 0.0 {
                    return (true, String::new());
                }
            }
        }
        thread::sleep(Duration::from_millis(40));
    }
    (false, "timed out waiting for YouTube stream".into())
}

fn has_selected_audio() -> bool {
    match mpv_get("track-list") {
        Some(Value::Array(tracks)) => tracks.iter().any(|t| {
            t.get("type").and_then(|v| v.as_str()) == Some("audio")
                && t.get("selected").and_then(|v| v.as_bool()) == Some(true)
        }),
        _ => false,
    }
}

fn add_audio_track(audio_url: &str, headers: Option<&Map<String, Value>>) -> bool {
    if audio_url.is_empty() {
        return true;
    }
    for attempt in 0..2 {
        if !mpv_command(vec![json!("audio-add"), json!(audio_url)]) {
            return false;
        }
        let deadline = Instant::now() + Duration::from_secs_f64(1.6);
        while Instant::now() < deadline {
            if has_selected_audio() {
                return true;
            }
            thread::sleep(Duration::from_millis(50));
        }
        if attempt == 0 {
            if let Some(h) = headers {
                if warm_url(audio_url, h, AUDIO_RETRY_DEADLINE) != "ok" {
                    return false;
                }
            }
        }
    }
    has_selected_audio()
}

fn mpv_header_fields(headers: &Map<String, Value>) -> Vec<Value> {
    header_pairs(&clean_headers(Some(&Value::Object(headers.clone()))))
        .into_iter()
        .filter(|(name, _)| {
            !name.eq_ignore_ascii_case("user-agent") && !name.eq_ignore_ascii_case("accept-encoding")
        })
        .map(|(name, value)| json!(format!("{}: {}", name, value)))
        .collect()
}

fn mpvpaper_header_options(headers: &Map<String, Value>) -> Vec<String> {
    let safe = clean_headers(Some(&Value::Object(headers.clone())));
    let mut options = Vec::new();
    let ua = header_string(&safe, "User-Agent");
    if !ua.is_empty() {
        options.push(format!("--user-agent=\"{}\"", ua));
    }
    let fields = mpv_header_fields(&safe);
    if !fields.is_empty() {
        let text = fields.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(",");
        // mpv needs "\," for commas inside a header value; mpvpaper's
        // option-string splitter consumes one level of backslash escaping.
        let text = text.replace(',', "\\,").replace('\\', "\\\\");
        options.push(format!("--http-header-fields=\"{}\"", text));
    }
    options
}

fn apply_http_headers(headers: &Map<String, Value>) {
    let safe = clean_headers(Some(&Value::Object(headers.clone())));
    let ua = header_string(&safe, "User-Agent");
    mpv_set("user-agent", json!(ua));
    mpv_set("http-header-fields", Value::Array(mpv_header_fields(&safe)));
}

fn spawn_nvpaper(url: &str, headers: &Map<String, Value>) -> (i32, String) {
    let p = paths();
    let bin = nvpaper_binary();
    if !Path::new(&bin).is_file() || !is_exec(Path::new(&bin)) {
        return (0, "pure renderer binary (nvpaper) is missing".into());
    }
    ensure_dirs();
    let _ = fs::remove_file(&p.socket);
    let (_, gpu) = renderer_config();
    let mut argv = vec![
        bin,
        url.to_string(),
        "--input-ipc-server".into(),
        p.socket.clone(),
        "--mute".into(),
        "--gpu".into(),
        gpu,
    ];
    let safe = clean_headers(Some(&Value::Object(headers.clone())));
    let ua = header_string(&safe, "User-Agent");
    if !ua.is_empty() {
        argv.push("--user-agent".into());
        argv.push(ua);
    }
    for field in mpv_header_fields(&safe) {
        if let Some(text) = field.as_str() {
            argv.push("--header".into());
            argv.push(text.to_string());
        }
    }
    match spawn_detached(&argv, Some(&p.logfile), Some(&p.state_dir)) {
        Ok(child) => {
            let pid = child.id() as i32;
            pid_write(pid);
            (pid, String::new())
        }
        Err(e) => (0, clean_error(&e.to_string())),
    }
}

fn spawn_renderer(url: &str, headers: &Map<String, Value>) -> (i32, String) {
    if use_nvpaper() {
        return spawn_nvpaper(url, headers);
    }
    spawn_mpvpaper_legacy(url, headers)
}

fn spawn_mpvpaper_legacy(url: &str, headers: &Map<String, Value>) -> (i32, String) {
    let p = paths();
    if !Path::new(&p.mpvpaper).is_file() || !is_exec(Path::new(&p.mpvpaper)) {
        return (0, "streaming renderer binary is missing".into());
    }
    ensure_dirs();
    let _ = fs::remove_file(&p.socket);
    let (_, cache_mb) = load_config();
    let back_mb = (cache_mb / 4).clamp(4, 16);
    let mut options_list: Vec<String> = vec![
        format!("--input-ipc-server={}", p.socket),
        "--mute=yes".into(),
        "--hwdec=auto-safe".into(),
        "--loop-file=inf".into(),
        "--ytdl=no".into(),
        "--no-osc".into(),
        "--no-osd-bar".into(),
        "--osd-level=0".into(),
        "--resume-playback=no".into(),
        "--save-position-on-quit=no".into(),
        "--msg-level=all=warn".into(),
        format!("--demuxer-max-bytes={}MiB", cache_mb),
        format!("--demuxer-max-back-bytes={}MiB", back_mb),
    ];
    options_list.extend(mpvpaper_header_options(headers));
    let options = options_list.join(" ");
    let argv = vec![
        p.mpvpaper.clone(),
        "-p".into(),
        "-a".into(),
        "full".into(),
        "-o".into(),
        options,
        "ALL".into(),
        url.to_string(),
    ];
    match spawn_detached(&argv, Some(&p.logfile), Some(&p.state_dir)) {
        Ok(child) => {
            let pid = child.id() as i32;
            pid_write(pid);
            (pid, String::new())
        }
        Err(e) => (0, clean_error(&e.to_string())),
    }
}

fn apply_controls(muted: Option<bool>, paused: Option<bool>) {
    if let Some(m) = muted {
        mpv_set("mute", json!(if m { "yes" } else { "no" }));
    }
    if let Some(p) = paused {
        mpv_set("pause", json!(if p { "yes" } else { "no" }));
    }
}

fn parse_bool_arg(value: &str) -> Option<bool> {
    match value.to_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn cmd_start(args: &[String]) -> i32 {
    if args.is_empty() || !is_video_id(&args[0]) {
        err_json("invalid video id");
        return 1;
    }
    let vid = &args[0];
    let muted = args.get(1).and_then(|s| parse_bool_arg(s)).unwrap_or(true);
    let paused = args.get(2).and_then(|s| parse_bool_arg(s)).unwrap_or(false);
    ensure_dirs();
    let mut last_error = String::new();
    let mut touched = false;
    for attempt in 0..START_ATTEMPTS {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(250));
        }
        let mut resolved = match resolve_urls(vid, attempt > 0) {
            Ok(r) => r,
            Err(e) => {
                last_error = if e.is_empty() { "could not resolve YouTube stream".into() } else { e };
                drop_url_cache(vid);
                continue;
            }
        };
        let warm_state = prepare_entry(vid, &mut resolved);
        if warm_state == "rejected" {
            last_error = "stream URL was rejected by YouTube (HTTP 403)".into();
            drop_url_cache(vid);
            continue;
        }
        let video_url = resolved.get("videoUrl").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let audio_url = resolved.get("audioUrl").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let headers = resolved.get("headers").and_then(|v| v.as_object()).cloned().unwrap_or_default();

        let pid = pid_read();
        if is_our_process(pid)
            && (!use_nvpaper() || is_nvpaper_process(pid))
            && Path::new(&paths().socket).exists()
        {
            let snap = snapshot_state();
            if snap.ipc {
                touched = true;
                write_current(vid);
                apply_http_headers(&headers);
                let mut loaded = false;
                let mut load_error = "could not give the stream to mpv".to_string();
                if mpv_command(vec![json!("loadfile"), json!(video_url), json!("replace")]) {
                    let (ok, err) = wait_loaded(&video_url, pid, 8.0, true);
                    loaded = ok;
                    if !err.is_empty() {
                        load_error = err;
                    }
                }
                if loaded {
                    add_audio_track(&audio_url, Some(&headers));
                    apply_controls(Some(muted), Some(paused));
                    out_json(&json!({"ok": true, "reused": true, "videoId": vid, "pid": pid}));
                    return 0;
                }
                last_error = if load_error.is_empty() { "stream did not load".into() } else { load_error };
                drop_url_cache(vid);
                // Keep the renderer alive; the next attempt loads a fresh,
                // warmed URL into the same mpv instance.
                continue;
            }
        }
        if is_our_process(pid) {
            kill_stream();
        } else {
            pid_remove();
        }
        touched = true;
        write_current(vid);
        let (new_pid, err) = spawn_renderer(&video_url, &headers);
        if new_pid == 0 {
            last_error = if err.is_empty() { "could not start streaming renderer".into() } else { err };
            drop_url_cache(vid);
            continue;
        }
        let (loaded, err) = wait_loaded(&video_url, new_pid, START_TIMEOUT, false);
        if loaded {
            add_audio_track(&audio_url, Some(&headers));
            apply_controls(Some(muted), Some(paused));
            out_json(&json!({"ok": true, "reused": false, "videoId": vid, "pid": new_pid}));
            return 0;
        }
        last_error = if err.is_empty() { "stream did not start".into() } else { err };
        drop_url_cache(vid);
        kill_stream();
    }
    if touched {
        kill_stream();
    }
    err_json(if last_error.is_empty() { "could not start YouTube stream" } else { &last_error });
    1
}

fn cmd_start_file(args: &[String]) -> i32 {
    if args.is_empty() {
        err_json("missing video path");
        return 1;
    }
    let path = &args[0];
    if !path.starts_with('/')
        || path.len() > 4096
        || path.contains('\0')
        || !Path::new(path).is_file()
    {
        err_json("video file not found");
        return 1;
    }
    let muted = args.get(1).and_then(|s| parse_bool_arg(s)).unwrap_or(true);
    let paused = args.get(2).and_then(|s| parse_bool_arg(s)).unwrap_or(false);
    if !use_nvpaper() {
        err_json("pure renderer (nvpaper) is not available");
        return 1;
    }
    ensure_dirs();
    let mut last_error = String::new();
    for attempt in 0..START_ATTEMPTS {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(250));
        }
        let pid = pid_read();
        if is_nvpaper_process(pid) && Path::new(&paths().socket).exists() {
            let snap = snapshot_state();
            if snap.ipc {
                write_current_local(path);
                let mut loaded = false;
                let mut load_error = "could not give the local video to nvpaper".to_string();
                if mpv_command(vec![json!("loadfile"), json!(path), json!("replace")]) {
                    let (ok, err) = wait_loaded(path, pid, 8.0, true);
                    loaded = ok;
                    if !err.is_empty() {
                        load_error = err;
                    }
                }
                if loaded {
                    apply_controls(Some(muted), Some(paused));
                    out_json(&json!({"ok": true, "reused": true, "videoId": "", "pid": pid}));
                    return 0;
                }
                last_error = load_error;
                if is_nvpaper_process(pid) {
                    continue;
                }
            }
        }
        if is_our_process(pid) {
            kill_stream();
        } else {
            pid_remove();
        }
        write_current_local(path);
        let headers = Map::new();
        let (new_pid, err) = spawn_nvpaper(path, &headers);
        if new_pid == 0 {
            last_error = if err.is_empty() { "could not start pure renderer".into() } else { err };
            continue;
        }
        let (loaded, err) = wait_loaded(path, new_pid, START_TIMEOUT, false);
        if loaded {
            apply_controls(Some(muted), Some(paused));
            out_json(&json!({"ok": true, "reused": false, "videoId": "", "pid": new_pid}));
            return 0;
        }
        last_error = if err.is_empty() { "local video did not start".into() } else { err };
        kill_stream();
    }
    err_json(if last_error.is_empty() { "could not play local video" } else { &last_error });
    1
}

fn cmd_resolve(args: &[String]) -> i32 {
    if args.is_empty() || !is_video_id(&args[0]) {
        err_json("invalid video id");
        return 1;
    }
    let vid = &args[0];
    let cached = cache_urls(vid);
    let mut resolved = match resolve_urls(vid, false) {
        Ok(r) => r,
        Err(e) => {
            err_json(if e.is_empty() { "could not resolve YouTube stream" } else { &e });
            return 1;
        }
    };
    let warm_state = prepare_entry(vid, &mut resolved);
    if warm_state != "ok" {
        err_json("stream URL was rejected by YouTube (HTTP 403)");
        return 1;
    }
    let was_warm = cached.as_ref().and_then(|c| c.get("warm")).and_then(|v| v.as_bool()) == Some(true);
    out_json(&json!({
        "ok": true,
        "videoId": vid,
        "cached": was_warm,
        "videoUrl": resolved.get("videoUrl").cloned().unwrap_or(json!("")),
        "audioUrl": resolved.get("audioUrl").cloned().unwrap_or(json!("")),
        "expiresAt": resolved.get("expiresAt").cloned().unwrap_or(json!(0)),
    }));
    0
}

fn cmd_prefetch(args: &[String]) -> i32 {
    if args.is_empty() {
        err_json("missing video id");
        return 1;
    }
    unsafe {
        libc::nice(10);
    }
    let mut ids: Vec<String> = Vec::new();
    for raw in args {
        if is_video_id(raw) && !ids.contains(raw) {
            ids.push(raw.clone());
        }
    }
    ids.truncate(5);
    let results: Vec<&'static str> = thread::scope(|scope| {
        let handles: Vec<_> = ids
            .iter()
            .map(|vid| {
                let vid = vid.clone();
                scope.spawn(move || {
                    let existing = cache_urls(&vid);
                    let audio_ok = existing
                        .as_ref()
                        .map(|e| {
                            e.get("audioUrl").and_then(|v| v.as_str()).map(|s| s.is_empty()).unwrap_or(true)
                                || e.get("audioWarm").and_then(|v| v.as_bool()) == Some(true)
                        })
                        .unwrap_or(false);
                    if let Some(e) = &existing {
                        if e.get("warm").and_then(|v| v.as_bool()) == Some(true) && audio_ok {
                            return "cached";
                        }
                    }
                    let mut entry = match resolve_urls(&vid, false) {
                        Ok(e) => e,
                        Err(_) => return "failed",
                    };
                    let state = prepare_entry(&vid, &mut entry);
                    if state == "ok" { "resolved" } else { "failed" }
                })
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    let resolved = results.iter().filter(|r| **r == "resolved").count();
    let cached = results.iter().filter(|r| **r == "cached").count();
    let failed = results.iter().filter(|r| **r == "failed").count();
    out_json(&json!({"ok": true, "resolved": resolved, "cached": cached, "failed": failed}));
    0
}

fn cmd_stop() -> i32 {
    kill_stream();
    out_json(&json!({"ok": true}));
    0
}

fn cmd_mute(args: &[String]) -> i32 {
    let muted = args.first().and_then(|s| parse_bool_arg(s));
    match muted {
        None => {
            err_json("mute needs 0 or 1");
            1
        }
        Some(m) => {
            let ok = mpv_set("mute", json!(if m { "yes" } else { "no" }));
            out_json(&json!({"ok": ok}));
            if ok { 0 } else { 1 }
        }
    }
}

fn cmd_pause(args: &[String]) -> i32 {
    let paused = args.first().and_then(|s| parse_bool_arg(s));
    match paused {
        None => {
            err_json("pause needs 0 or 1");
            1
        }
        Some(p) => {
            let ok = mpv_set("pause", json!(if p { "yes" } else { "no" }));
            out_json(&json!({"ok": ok}));
            if ok { 0 } else { 1 }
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
    match cmd {
        "start" => cmd_start(rest),
        "start-file" => cmd_start_file(rest),
        "resolve" => cmd_resolve(rest),
        "prefetch" => cmd_prefetch(rest),
        "stop" => cmd_stop(),
        "status" => cmd_status(),
        "mute" => cmd_mute(rest),
        "pause" => cmd_pause(rest),
        _ => {
            err_json("unknown command");
            1
        }
    }
}

#[allow(dead_code)]
fn _unused(_: OpenOptions, _: HashSet<String>) {}
