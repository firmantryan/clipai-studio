//! Shared helpers: paths, JSON files, child processes with cancel support, translations, events.
use anyhow::{anyhow, Result};
use once_cell::sync::{Lazy, OnceCell};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncReadExt;

// ---------- app handle & events ----------
pub static APP: OnceCell<AppHandle> = OnceCell::new();

pub fn emit(event: &str, payload: Value) {
    if let Some(app) = APP.get() {
        let _ = app.emit(event, payload);
    } else if std::env::var("CLIPAI_ECHO").is_ok() {
        // test harness without a window: events go to stderr
        eprintln!("@{event} {payload}");
    }
}

/// progress line under the busy overlay: text, 0..1 progress, optional stage
pub fn send(text: &str, progress: Option<f64>, stage: Option<&str>) {
    emit("status", json!({ "text": text, "progress": progress, "stage": stage }));
}
pub fn say(text: &str) {
    send(text, None, None);
}
pub fn say_p(text: &str, p: f64) {
    send(text, Some(p), None);
}

// ---------- translations (English source strings, Indonesian dictionary) ----------
static ID: Lazy<HashMap<String, String>> =
    Lazy::new(|| serde_json::from_str(include_str!("lang_id.json")).unwrap_or_default());
static LANG: Lazy<Mutex<String>> = Lazy::new(|| Mutex::new("en".into()));

pub fn set_lang(l: &str) {
    *LANG.lock().unwrap() = if l == "id" { "id".into() } else { "en".into() };
}
pub fn lang() -> String {
    LANG.lock().unwrap().clone()
}
pub fn t(s: &str) -> String {
    if lang() == "id" {
        if let Some(v) = ID.get(s) {
            return v.clone();
        }
    }
    s.to_string()
}
/// translate and fill {0}, {1}, …
pub fn tf(s: &str, args: &[String]) -> String {
    let mut r = t(s);
    for (i, a) in args.iter().enumerate() {
        r = r.replace(&format!("{{{}}}", i), a);
    }
    r
}
#[macro_export]
macro_rules! tr {
    ($s:expr) => { $crate::util::t($s) };
    ($s:expr, $($a:expr),+ $(,)?) => { $crate::util::tf($s, &[$(format!("{}", $a)),+]) };
}

// ---------- cancel ----------
/// internal marker for a cancelled task; the window hides errors with this text
pub const CANCELLED_MSG: &str = "Dibatalkan";
static CANCELLED: AtomicBool = AtomicBool::new(false);
static RUNNING: Lazy<Mutex<HashSet<u32>>> = Lazy::new(|| Mutex::new(HashSet::new()));

pub fn cancelled_err() -> anyhow::Error {
    anyhow!(CANCELLED_MSG)
}
pub fn is_cancel(e: &anyhow::Error) -> bool {
    e.to_string() == CANCELLED_MSG
}
pub fn is_cancelled() -> bool {
    CANCELLED.load(Ordering::SeqCst)
}
pub fn check_cancel() -> Result<()> {
    if is_cancelled() {
        Err(cancelled_err())
    } else {
        Ok(())
    }
}
pub fn reset_cancel() {
    CANCELLED.store(false, Ordering::SeqCst);
}
pub fn cancel_all() {
    CANCELLED.store(true, Ordering::SeqCst);
    let pids: Vec<u32> = RUNNING.lock().unwrap().iter().copied().collect();
    for pid in pids {
        kill_tree(pid);
    }
}

/// stop a process and everything it started
pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut c = std::process::Command::new("taskkill");
        c.args(["/PID", &pid.to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null());
        hide_window_std(&mut c);
        let _ = c.status();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
}

#[cfg(windows)]
pub fn hide_window_std(c: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000);
}
#[cfg(not(windows))]
pub fn hide_window_std(_c: &mut std::process::Command) {}

pub fn command(exe: &Path) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(exe);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    c.kill_on_drop(true);
    c
}

pub struct Output {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

pub struct RunOpts<'a> {
    /// background work: not stopped by the global Cancel button
    pub bg: bool,
    pub cwd: Option<PathBuf>,
    pub keep_stdout: bool,
    /// called with every chunk of stderr text (ffmpeg progress, whisper progress, …)
    pub on_err: Option<&'a mut (dyn FnMut(&str) + Send)>,
    /// called with every chunk of stdout text
    pub on_out: Option<&'a mut (dyn FnMut(&str) + Send)>,
    /// extra pid registry for jobs that are cancelled on their own (downloads)
    pub job: Option<&'a Job>,
}
impl<'a> Default for RunOpts<'a> {
    fn default() -> Self {
        RunOpts { bg: false, cwd: None, keep_stdout: false, on_err: None, on_out: None, job: None }
    }
}

/// a cancellable group of processes (one background download)
#[derive(Default)]
pub struct Job {
    pub pids: Mutex<HashSet<u32>>,
    pub cancelled: AtomicBool,
}
impl Job {
    pub fn kill(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        for pid in self.pids.lock().unwrap().iter() {
            kill_tree(*pid);
        }
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// run a program, streaming its output to callbacks; tracked for Cancel unless bg
pub async fn run_proc(exe: &Path, args: &[String], mut o: RunOpts<'_>) -> Result<Output> {
    if !o.bg && is_cancelled() {
        return Err(cancelled_err());
    }
    let mut c = command(exe);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(d) = &o.cwd {
        c.current_dir(d);
    }
    let mut child = c.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            anyhow!("ENOENT: {}", exe.display())
        } else {
            anyhow!("{}: {}", exe.display(), e)
        }
    })?;
    let pid = child.id().unwrap_or(0);
    if !o.bg {
        RUNNING.lock().unwrap().insert(pid);
    }
    if let Some(j) = o.job {
        j.pids.lock().unwrap().insert(pid);
    }
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let mut stdout = Vec::new();
    let mut stderr = String::new();
    let mut ob = vec![0u8; 65536];
    let mut eb = vec![0u8; 16384];
    let (mut out_done, mut err_done) = (false, false);
    while !out_done || !err_done {
        tokio::select! {
            r = out.read(&mut ob), if !out_done => match r {
                Ok(0) | Err(_) => out_done = true,
                Ok(n) => {
                    if o.keep_stdout { stdout.extend_from_slice(&ob[..n]); }
                    if let Some(f) = o.on_out.as_mut() { f(&String::from_utf8_lossy(&ob[..n])); }
                }
            },
            r = err.read(&mut eb), if !err_done => match r {
                Ok(0) | Err(_) => err_done = true,
                Ok(n) => {
                    let s = String::from_utf8_lossy(&eb[..n]).to_string();
                    if let Some(f) = o.on_err.as_mut() { f(&s); }
                    stderr.push_str(&s);
                    if stderr.len() > 400_000 { let cut = stderr.len() - 200_000; stderr = stderr[floor_char(&stderr, cut)..].to_string(); }
                }
            },
        }
    }
    let status = child.wait().await?;
    RUNNING.lock().unwrap().remove(&pid);
    if let Some(j) = o.job {
        j.pids.lock().unwrap().remove(&pid);
    }
    if !o.bg && is_cancelled() {
        return Err(cancelled_err());
    }
    Ok(Output { code: status.code().unwrap_or(-1), stdout, stderr })
}

pub fn floor_char(s: &str, mut i: usize) -> usize {
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i.min(s.len())
}
pub fn tail(s: &str, n: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    chars[chars.len().saturating_sub(n)..].iter().collect()
}
pub fn head(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

// ---------- paths ----------
pub static DATA_DIR: OnceCell<PathBuf> = OnceCell::new();
pub static RES_DIR: OnceCell<PathBuf> = OnceCell::new();
pub static FFMPEG: OnceCell<PathBuf> = OnceCell::new();

/// data folder: kept at %APPDATA%\Potongin so data from older versions keeps working
pub fn data_dir() -> PathBuf {
    DATA_DIR.get().cloned().unwrap_or_else(|| PathBuf::from("."))
}
pub fn res_dir() -> PathBuf {
    RES_DIR.get().cloned().unwrap_or_else(|| PathBuf::from("."))
}
pub fn ffmpeg() -> PathBuf {
    FFMPEG.get().cloned().unwrap_or_else(|| PathBuf::from("ffmpeg"))
}
pub fn cache_dir() -> PathBuf {
    let d = data_dir().join("cache");
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn alat_dir() -> PathBuf {
    data_dir().join("alat")
}
pub fn temp_dir() -> PathBuf {
    std::env::temp_dir()
}
pub fn make_temp(prefix: &str) -> Result<PathBuf> {
    let d = tempfile::Builder::new().prefix(prefix).tempdir_in(temp_dir())?;
    Ok(d.keep())
}
pub fn videos_dir() -> PathBuf {
    dirs::video_dir().unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join("Videos"))
}
pub fn exe_name(base: &str) -> String {
    if cfg!(windows) { format!("{base}.exe") } else { base.to_string() }
}

/// URL the window can load a local file from (Tauri asset protocol)
pub fn file_url(p: &Path) -> String {
    let s = p.to_string_lossy();
    let enc = urlencoding::encode(&s);
    if cfg!(windows) {
        format!("http://asset.localhost/{enc}")
    } else {
        format!("asset://localhost/{enc}")
    }
}

pub fn file_name(p: &str) -> String {
    Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| p.to_string())
}

// ---------- JSON files ----------
pub fn read_json(f: &Path) -> Option<Value> {
    std::fs::read_to_string(f).ok().and_then(|s| serde_json::from_str(&s).ok())
}
pub fn write_json(f: &Path, v: &Value) -> Result<()> {
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = PathBuf::from(format!("{}.tmp", f.display()));
    std::fs::write(&tmp, serde_json::to_string(v)?)?;
    std::fs::rename(&tmp, f)?;
    Ok(())
}

/// read a cached JSON result from the cache folder, or make and save it
pub async fn cached<F, Fut>(name: &str, make: F) -> Result<Value>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<Value>>,
{
    let f = cache_dir().join(name);
    if let Some(v) = read_json(&f) {
        if !v.is_null() {
            return Ok(v);
        }
    }
    let v = make().await?;
    write_json(&f, &v)?;
    Ok(v)
}

pub fn sha1_hex(s: &str) -> String {
    use sha1::{Digest, Sha1};
    let mut h = Sha1::new();
    h.update(s.as_bytes());
    hex::encode(h.finalize())
}

/// replace characters that aren't safe in a file name
pub fn slug(t: &str) -> String {
    static RE: Lazy<regex::Regex> = Lazy::new(|| regex::Regex::new(r"[^\w.-]+").unwrap());
    RE.replace_all(t, "_").to_string()
}

/// an unused file name: "title.mp4", "title 2.mp4", ...
pub fn free_name(file: &Path) -> PathBuf {
    if !file.exists() {
        return file.to_path_buf();
    }
    let ext = file.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let s = file.to_string_lossy();
    let stem = &s[..s.len() - ext.len()];
    for k in 2.. {
        let p = PathBuf::from(format!("{stem} {k}{ext}"));
        if !p.exists() {
            return p;
        }
    }
    unreachable!()
}

pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

// ---------- small JSON accessors (the window sends plain JS objects) ----------
pub trait V {
    fn f(&self, k: &str) -> f64;
    fn fo(&self, k: &str) -> Option<f64>;
    fn s(&self, k: &str) -> String;
    fn b(&self, k: &str) -> bool;
    fn arr(&self, k: &str) -> Vec<Value>;
}
impl V for Value {
    fn f(&self, k: &str) -> f64 {
        self.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
    }
    fn fo(&self, k: &str) -> Option<f64> {
        self.get(k).and_then(|v| v.as_f64())
    }
    fn s(&self, k: &str) -> String {
        match self.get(k) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        }
    }
    fn b(&self, k: &str) -> bool {
        match self.get(k) {
            Some(Value::Bool(b)) => *b,
            Some(Value::Null) | None => false,
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) != 0.0,
            Some(Value::String(s)) => !s.is_empty(),
            _ => true,
        }
    }
    fn arr(&self, k: &str) -> Vec<Value> {
        self.get(k).and_then(|v| v.as_array()).cloned().unwrap_or_default()
    }
}

/// JS-like number rounding to n decimals (returns a number, like +x.toFixed(n))
pub fn fix(x: f64, n: i32) -> f64 {
    let p = 10f64.powi(n);
    (x * p).round() / p
}
/// JS-like toFixed for strings
pub fn fixs(x: f64, n: usize) -> String {
    format!("{:.*}", n, x)
}
/// number to text without a trailing ".0" (like JS String(n))
pub fn num(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{}", x)
    }
}
