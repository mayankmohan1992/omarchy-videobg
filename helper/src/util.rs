use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

pub struct Paths {
    pub home: String,
    pub state_home: String,
    pub state_dir: String,
    pub config_file: String,
    pub cache_home: String,
    pub yt_cache_dir: String,
    pub data_home: String,
    pub library_dir: String,
    pub bg_link: String,
    pub theme_bg_dir: String,
    pub runtime_dir: String,
    pub socket: String,
    pub url_cache_file: String,
    pub url_lock_file: String,
    pub resolve_lock_dir: String,
    pub pidfile: String,
    pub current_file: String,
    pub logfile: String,
    pub bin_dir: String,
    pub plugin_dir: String,
    pub mpvpaper: String,
    pub uid: u32,
}

static PATHS: OnceLock<Paths> = OnceLock::new();

pub fn paths() -> &'static Paths {
    PATHS.get_or_init(|| {
        let home = env::var("HOME").unwrap_or_else(|_| "/home/mayank".to_string());
        let state_home = env_nonempty("XDG_STATE_HOME").unwrap_or_else(|| format!("{}/.local/state", home));
        let config_home = env_nonempty("XDG_CONFIG_HOME").unwrap_or_else(|| format!("{}/.config", home));
        let data_home = env_nonempty("XDG_DATA_HOME").unwrap_or_else(|| format!("{}/.local/share", home));
        let cache_home = env_nonempty("XDG_CACHE_HOME").unwrap_or_else(|| format!("{}/.cache", home));
        let runtime_dir = env_nonempty("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".to_string());
        let uid = unsafe { libc::getuid() };
        let exe = env::current_exe().ok();
        let bin_dir = exe
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("{}/.config/omarchy/plugins/mayank.videobg/bin", home));
        let state_dir = format!("{}/omarchy/videobg", state_home);
        let plugin_dir = Path::new(&bin_dir).parent().map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("{}/.config/omarchy/plugins/mayank.videobg", home));
        Paths {
            state_home: state_home.clone(),
            home,
            config_file: format!("{}/omarchy/videobg/config.json", config_home),
            cache_home: cache_home.clone(),
            yt_cache_dir: format!("{}/videobg/youtube", cache_home),
            library_dir: format!("{}/videobg/library", data_home),
            data_home,
            bg_link: format!("{}/omarchy/current/background", state_home),
            theme_bg_dir: format!("{}/omarchy/current/theme/backgrounds", state_home),
            socket: format!("{}/videobg-mpv-{}.sock", runtime_dir, uid),
            url_cache_file: format!("{}/videobg-stream-urls-{}.json", runtime_dir, uid),
            url_lock_file: format!("{}/videobg-stream-urls-{}.json.lock", runtime_dir, uid),
            resolve_lock_dir: format!("{}/videobg-resolve-{}", runtime_dir, uid),
            pidfile: format!("{}/stream.pid", state_dir),
            current_file: format!("{}/stream-current.json", state_dir),
            logfile: format!("{}/stream.log", state_dir),
            mpvpaper: format!("{}/mpvpaper", bin_dir),
            bin_dir,
            plugin_dir,
            runtime_dir,
            uid,
            state_dir,
        }
    })
}

fn env_nonempty(key: &str) -> Option<String> {
    env::var(key).ok().filter(|v| !v.is_empty())
}

pub fn ensure_dir(path: &str) {
    let _ = fs::create_dir_all(path);
}

pub fn ensure_dirs() {
    let p = paths();
    ensure_dir(&p.state_dir);
    if let Some(parent) = Path::new(&p.config_file).parent() {
        ensure_dir(&parent.to_string_lossy());
    }
    ensure_dir(&p.library_dir);
}

pub fn read_json(path: &str) -> Option<Value> {
    fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok())
}

pub fn read_json_obj(path: &str) -> Map<String, Value> {
    match read_json(path) {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

pub fn write_json_atomic(path: &str, value: &Value) -> std::io::Result<()> {
    if let Some(parent) = Path::new(path).parent() {
        fs::create_dir_all(parent)?;
    }
    let parent = Path::new(path).parent().unwrap_or_else(|| Path::new("/tmp"));
    let mut salt = 0u32;
    let tmp = loop {
        let pid = std::process::id();
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
        let candidate = parent.join(format!(".tmp-{}-{}-{}", pid, nanos, salt));
        match OpenOptions::new().write(true).create_new(true).mode(0o600).open(&candidate) {
            Ok(mut f) => {
                let mut text = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into());
                text.push('\n');
                let res = f.write_all(text.as_bytes());
                drop(f);
                if let Err(e) = res {
                    let _ = fs::remove_file(&candidate);
                    return Err(e);
                }
                break candidate;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                salt = salt.wrapping_add(1);
                continue;
            }
            Err(e) => return Err(e),
        }
    };
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

pub fn out_json(value: &Value) {
    println!("{}", serde_json::to_string(value).unwrap_or_else(|_| "{}".into()));
}

pub fn err_json(message: &str) {
    out_json(&json!({"ok": false, "error": message}));
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn now_s() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn clean_text(value: Option<&Value>, limit: usize) -> String {
    match value {
        Some(Value::String(s)) => clean_str(s, limit),
        _ => String::new(),
    }
}

pub fn clean_raw(value: &str, limit: usize) -> String {
    clean_str(value, limit)
}

pub fn clean_str(value: &str, limit: usize) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    for ch in value.chars() {
        if ch <= '\u{1f}' || ch == '\u{7f}' {
            pending_space = true;
            continue;
        }
        if ch.is_whitespace() {
            pending_space = true;
            continue;
        }
        if pending_space && !out.is_empty() {
            out.push(' ');
        }
        pending_space = false;
        out.push(ch);
    }
    truncate_chars(out.trim(), limit)
}

pub fn truncate_chars(s: &str, limit: usize) -> String {
    s.chars().take(limit).collect()
}

pub fn get_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|x| x.as_str())
}

pub fn get_str_or<'a>(v: &'a Value, key: &str, default: &'a str) -> &'a str {
    get_str(v, key).unwrap_or(default)
}

pub fn get_bool(v: &Value, key: &str) -> Option<bool> {
    v.get(key).and_then(|x| x.as_bool())
}

pub fn get_i64(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(|x| {
        if let Some(i) = x.as_i64() { Some(i) } else { x.as_f64().map(|f| f as i64) }
    })
}

pub fn value_int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<f64>().map(|f| f as i64).unwrap_or(0),
        Some(Value::Bool(b)) => if *b { 1 } else { 0 },
        _ => 0,
    }
}

pub fn expand_tilde(path: &str) -> String {
    let p = paths();
    if path == "~" {
        return p.home.clone();
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return format!("{}/{}", p.home, rest);
    }
    path.to_string()
}

pub fn abspath(path: &str) -> String {
    let raw = Path::new(path);
    let joined = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        PathBuf::from(env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))).join(raw)
    };
    normalize_path(&joined).to_string_lossy().to_string()
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from("/")
    } else {
        out
    }
}

pub fn basename(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return path.to_string();
    }
    trimmed.rsplit('/').next().unwrap_or(trimmed).to_string()
}

pub fn python_splitext(name: &str) -> (String, String) {
    let base = basename(name);
    match base.rfind('.') {
        Some(idx) if idx > 0 => (base[..idx].to_string(), base[idx..].to_string()),
        _ => (base.clone(), String::new()),
    }
}

pub fn clean_name(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    let base = if trimmed.is_empty() { path } else { trimmed.rsplit('/').next().unwrap_or(trimmed) };
    let (stem, _) = python_splitext(base);
    let stem = if stem.is_empty() { base.to_string() } else { stem };
    truncate_chars(&stem, 256)
}

pub const VIDEO_EXTS: [&str; 6] = [".mp4", ".m4v", ".mov", ".webm", ".mkv", ".avi"];
pub const IMAGE_EXTS: [&str; 5] = [".jpg", ".jpeg", ".png", ".bmp", ".webp"];

pub fn is_video(path: &str) -> bool {
    let (_, ext) = python_splitext(path);
    VIDEO_EXTS.contains(&ext.to_lowercase().as_str())
}

pub fn is_image(path: &str) -> bool {
    let (_, ext) = python_splitext(path);
    IMAGE_EXTS.contains(&ext.to_lowercase().as_str())
}

pub fn is_video_id(s: &str) -> bool {
    s.len() == 11 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn is_playlist_id(s: &str) -> bool {
    (10..=128).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub struct Capture {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

impl Capture {
    pub fn failed(msg: &str) -> Self {
        Capture {
            code: 1,
            stdout: String::new(),
            stderr: msg.to_string(),
            stdout_truncated: false,
            stderr_truncated: false,
        }
    }
}

const DEFAULT_STDOUT_LIMIT: usize = 8 * 1024 * 1024;
const DEFAULT_STDERR_LIMIT: usize = 256 * 1024;

fn read_bounded<R: Read>(mut pipe: R, limit: usize, truncated: &AtomicBool) -> Vec<u8> {
    let mut buf = Vec::with_capacity(limit.min(64 * 1024));
    let mut chunk = [0u8; 16 * 1024];
    loop {
        match pipe.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let room = limit.saturating_sub(buf.len());
                if n > room {
                    buf.extend_from_slice(&chunk[..room]);
                    truncated.store(true, Ordering::Relaxed);
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    buf
}

fn run_capture_limited(
    argv: &[String],
    timeout_s: f64,
    max_stdout: usize,
    max_stderr: usize,
) -> Capture {
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Capture::failed(&e.to_string()),
    };
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_truncated = Arc::new(AtomicBool::new(false));
    let stderr_truncated = Arc::new(AtomicBool::new(false));
    let out_flag = stdout_truncated.clone();
    let err_flag = stderr_truncated.clone();
    let out_thread = thread::spawn(move || {
        stdout_pipe
            .map(|p| read_bounded(p, max_stdout, &out_flag))
            .unwrap_or_default()
    });
    let err_thread = thread::spawn(move || {
        stderr_pipe
            .map(|p| read_bounded(p, max_stderr, &err_flag))
            .unwrap_or_default()
    });
    let deadline = Instant::now() + Duration::from_secs_f64(timeout_s.max(0.05));
    let mut timed_out = false;
    let status = loop {
        if stdout_truncated.load(Ordering::Relaxed) || stderr_truncated.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => break None,
        }
    };
    let out_buf = out_thread.join().unwrap_or_default();
    let err_buf = err_thread.join().unwrap_or_default();
    let stdout_over = stdout_truncated.load(Ordering::Relaxed);
    let stderr_over = stderr_truncated.load(Ordering::Relaxed);
    let code = if timed_out {
        124
    } else if stdout_over || stderr_over {
        125
    } else {
        status.and_then(|s| s.code()).unwrap_or(1)
    };
    Capture {
        code,
        stdout: String::from_utf8_lossy(&out_buf).to_string(),
        stderr: String::from_utf8_lossy(&err_buf).to_string(),
        stdout_truncated: stdout_over,
        stderr_truncated: stderr_over,
    }
}

pub fn run_capture(argv: &[String], timeout_s: f64) -> Capture {
    run_capture_limited(argv, timeout_s, DEFAULT_STDOUT_LIMIT, DEFAULT_STDERR_LIMIT)
}

pub fn which(name: &str) -> Option<String> {
    if name.contains('/') {
        let p = Path::new(name);
        return if is_exec(p) { Some(name.to_string()) } else { None };
    }
    let path_var = env::var("PATH").unwrap_or_default();
    for dir in path_var.split(':') {
        if dir.is_empty() {
            continue;
        }
        let candidate = format!("{}/{}", dir, name);
        if is_exec(Path::new(&candidate)) {
            return Some(candidate);
        }
    }
    None
}

pub fn is_exec(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(m) => {
            use std::os::unix::fs::PermissionsExt;
            m.is_file() && (m.permissions().mode() & 0o111) != 0
        }
        Err(_) => false,
    }
}

pub fn realpath(path: &str) -> Option<String> {
    fs::canonicalize(path).ok().map(|p| p.to_string_lossy().to_string())
}

// ---------------------------------------------------------------- URL helpers

pub fn url_encode(s: &str, safe_slash: bool) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved || (safe_slash && b == b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    out.push(v);
                    i += 3;
                    continue;
                }
                out.push(b'%');
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn parse_url_parts(candidate: &str) -> Option<(String, String, String)> {
    let (scheme, rest) = match candidate.split_once("://") {
        Some((s, r)) => (s.to_lowercase(), r),
        None => ("https".to_string(), candidate),
    };
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority_end = rest.find(|c| c == '/' || c == '?' || c == '#').unwrap_or(rest.len());
    let mut authority = &rest[..authority_end];
    let tail = &rest[authority_end..];
    if let Some(idx) = authority.rfind('@') {
        authority = &authority[idx + 1..];
    }
    let host = if authority.starts_with('[') {
        authority.split(']').next().unwrap_or("").trim_start_matches('[').to_string()
    } else {
        authority.split(':').next().unwrap_or("").to_string()
    };
    let without_frag = tail.split('#').next().unwrap_or("");
    let (path, query) = match without_frag.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (without_frag.to_string(), String::new()),
    };
    let path = if path.is_empty() { "/".to_string() } else { path };
    Some((host.to_lowercase(), path, query))
}

pub fn query_value(query: &str, key: &str) -> Option<String> {
    let mut found: Option<String> = None;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        if percent_decode(k) == key {
            // Python parse_qs drops blank values by default.
            let val = percent_decode(v);
            if !val.is_empty() || v.is_empty() {
                if !val.is_empty() {
                    found = Some(val);
                    break;
                }
            }
        }
    }
    found
}

pub fn url_host(url: &str) -> Option<String> {
    parse_url_parts(url).map(|(h, _, _)| h)
}

// ---------------------------------------------------------------- curl helper

pub fn curl_get(url: &str, headers: &[(&str, &str)], timeout_s: f64, max_bytes: usize) -> Result<Vec<u8>, String> {
    let curl = if Path::new("/usr/bin/curl").exists() { "/usr/bin/curl".to_string() }
        else { which("curl").ok_or_else(|| "curl not found".to_string())? };
    let mut argv = vec![
        curl, "-sS".into(), "-L".into(), "--max-time".into(), format!("{:.2}", timeout_s),
    ];
    for (k, v) in headers {
        argv.push("-H".into());
        argv.push(format!("{}: {}", k, v));
    }
    argv.push(url.to_string());
    let cap = run_capture_limited(&argv, timeout_s + 2.0, max_bytes, DEFAULT_STDERR_LIMIT);
    if cap.stdout_truncated {
        return Err(format!("response exceeded {} bytes", max_bytes));
    }
    if cap.stderr_truncated {
        return Err(format!("stderr exceeded {} bytes", DEFAULT_STDERR_LIMIT));
    }
    if cap.code != 0 {
        return Err(cap.stderr);
    }
    Ok(cap.stdout.into_bytes())
}

// ---------------------------------------------------------------- file locks

pub struct FileLock {
    file: File,
}

impl FileLock {
    pub fn open(path: &str) -> std::io::Result<Self> {
        let file = OpenOptions::new().create(true).read(true).write(true).mode(0o600).open(path)?;
        Ok(FileLock { file })
    }
    pub fn lock_exclusive(&self) {
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_EX);
        }
    }
    pub fn lock_shared(&self) {
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_SH);
        }
    }
    pub fn unlock(&self) {
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

// ---------------------------------------------------------------- process helpers

pub fn kill_child_tree(pid: i32, sig: i32) {
    if pid > 1 {
        unsafe {
            libc::kill(pid, sig);
        }
    }
}

pub fn spawn_detached(argv: &[String], stdout_path: Option<&str>, cwd: Option<&str>) -> std::io::Result<Child> {
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]).stdin(Stdio::null());
    if let Some(path) = stdout_path {
        let log = match OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(path) {
            Ok(f) => f,
            Err(_) => OpenOptions::new().write(true).open("/dev/null")?,
        };
        let err_log = log.try_clone()?;
        cmd.stdout(Stdio::from(log)).stderr(Stdio::from(err_log));
    } else {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
    }
    if let Some(dir) = cwd {
        if Path::new(dir).is_dir() {
            cmd.current_dir(dir);
        }
    }
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    cmd.spawn()
}

pub fn write_file_atomic_plain(path: &str, content: &str) -> std::io::Result<()> {
    let parent = Path::new(path).parent().unwrap_or_else(|| Path::new("/tmp"));
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".tmp-{}-{}", std::process::id(), now_ms()));
    fs::write(&tmp, content)?;
    fs::rename(&tmp, path)
}

pub fn map_get_vec(map: &Map<String, Value>, key: &str) -> Vec<Value> {
    map.get(key).and_then(|v| v.as_array()).cloned().unwrap_or_default()
}


#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Vec<String> {
        vec!["/bin/sh".into(), "-c".into(), script.into()]
    }

    #[test]
    fn capture_normal_output() {
        let cap = run_capture_limited(&sh("printf out; printf err >&2"), 2.0, 1024, 1024);
        assert_eq!(cap.code, 0);
        assert_eq!(cap.stdout, "out");
        assert_eq!(cap.stderr, "err");
        assert!(!cap.stdout_truncated && !cap.stderr_truncated);
    }

    #[test]
    fn stdout_is_bounded_while_reading() {
        let started = Instant::now();
        let cap = run_capture_limited(
            &sh("head -c 1000000 /dev/zero; sleep 30"),
            5.0,
            4096,
            4096,
        );
        assert!(stdout_truncated(&cap));
        assert_eq!(cap.code, 125);
        assert!(cap.stdout.len() <= 4096);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn stderr_is_bounded_while_reading() {
        let started = Instant::now();
        let cap = run_capture_limited(
            &sh("head -c 1000000 /dev/zero >&2; sleep 30"),
            5.0,
            4096,
            4096,
        );
        assert!(cap.stderr_truncated);
        assert_eq!(cap.code, 125);
        assert!(cap.stderr.len() <= 4096);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    fn stdout_truncated(cap: &Capture) -> bool {
        cap.stdout_truncated
    }
}
