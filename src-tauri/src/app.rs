//! Window requests (formerly Electron ipcMain handlers): import, preview, settings, projects, files.
use crate::util::*;
use crate::{args, media, secret};
use anyhow::{anyhow, Result};
use base64::Engine;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Mutex;
use tokio::sync::mpsc;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

// ---------- settings & keys ----------
pub fn settings_file() -> PathBuf {
    data_dir().join("settings.json")
}
#[derive(Clone)]
pub struct Dattio {
    pub key: String,
    pub base: String,
    pub model: String,
}
#[derive(Clone)]
pub struct Settings {
    pub planner: String,
    pub gemini_key: String,
    pub model: String,
    pub dattio: Dattio,
}
pub fn get_settings() -> Settings {
    let s = read_json(&settings_file()).unwrap_or(json!({}));
    let gemini_key = secret::decrypt(&s.s("key"));
    let dattio_key = secret::decrypt(&s.s("dattioKey"));
    let planner = if s.s("planner").is_empty() {
        if !gemini_key.is_empty() && dattio_key.is_empty() { "gemini" } else { "dattio" }.to_string()
    } else {
        s.s("planner")
    };
    Settings {
        planner,
        model: if s.s("model").is_empty() { crate::ai::GEMINI_DEFAULT_MODEL.into() } else { s.s("model") },
        gemini_key,
        dattio: Dattio {
            key: dattio_key,
            base: if s.s("dattioBase").is_empty() { crate::ai::DEFAULT_BASE.into() } else { s.s("dattioBase") },
            model: if s.s("dattioModel").is_empty() { crate::ai::DEFAULT_MODEL.into() } else { s.s("dattioModel") },
        },
    }
}

/// file identity: the same footage doesn't need to be analyzed again
pub fn fingerprint(p: &str) -> Result<String> {
    let st = std::fs::metadata(p)?;
    // same number as Node.js mtimeMs, so the cache from ClipAI 1.x is reused
    let mt = st.modified()?.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as f64 * 1e3 + d.subsec_nanos() as f64 / 1e6).unwrap_or(0.0);
    Ok(sha1_hex(&format!("{}|{}|{}", p, st.len(), num(mt)))[..16].to_string())
}

/// videos that can play directly are used as-is (like copy-paste)
fn playable(file: &str, info: &Value) -> bool {
    static EXT: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\.(mp4|m4v|mov|webm)$").unwrap());
    EXT.is_match(file)
        && matches!(info.s("vcodec").as_str(), "h264" | "vp9" | "av1")
        && info.s("pix") == "yuv420p"
        && info.s("hdr").is_empty()
        && !info.b("interlaced")
        && info.f("width").max(info.f("height")) <= 2200.0
}

/// the file read for analysis: the proxy if it exists, otherwise the original
pub fn src_of(clip: &Value) -> String {
    let p = clip.s("proxy");
    if !p.is_empty() && Path::new(&p).exists() { p } else { clip.s("path") }
}

fn media_send(m: Value) {
    emit("media", m);
}

// ---------- background preparation queue (one task at a time) ----------
type Task = Pin<Box<dyn Future<Output = ()> + Send>>;
static BG: Lazy<mpsc::UnboundedSender<Task>> = Lazy::new(|| {
    let (tx, mut rx) = mpsc::unbounded_channel::<Task>();
    tauri::async_runtime::spawn(async move {
        while let Some(t) = rx.recv().await {
            t.await;
        }
    });
    tx
});
static BG_PENDING: Lazy<Mutex<HashSet<String>>> = Lazy::new(|| Mutex::new(HashSet::new()));
fn bg_prepare<F: Future<Output = ()> + Send + 'static>(key: String, task: F) {
    if !BG_PENDING.lock().unwrap().insert(key.clone()) {
        return;
    }
    let _ = BG.send(Box::pin(async move {
        task.await;
        BG_PENDING.lock().unwrap().remove(&key);
    }));
}

pub type Reporter = std::sync::Arc<dyn Fn(&str, Option<f64>) + Send + Sync>;
pub fn status_reporter() -> Reporter {
    std::sync::Arc::new(|t: &str, p: Option<f64>| send(t, p, None))
}

fn part_of(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.rfind('.') {
        Some(i) => PathBuf::from(format!("{}.part{}", &s[..i], &s[i..])),
        None => PathBuf::from(format!("{s}.part")),
    }
}

pub async fn import_media(file: &str, kind: &str, report: Option<Reporter>) -> Result<Value> {
    static IMG: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\.(jpe?g|png|webp|bmp)$").unwrap());
    let image = kind == "video" && IMG.is_match(file);
    let info = if image { json!({ "duration": 10, "hasVideo": true, "hasAudio": false }) } else { media::probe(file).await? };
    let name = file_name(file);
    if info.f("duration") <= 0.0 {
        return Err(anyhow!("{}{}", tr!("Unrecognized format: "), name));
    }
    if kind == "video" && !info.b("hasVideo") {
        return Err(anyhow!("{}{}", tr!("Not a video file: "), name));
    }
    if kind == "audio" && !info.b("hasAudio") {
        return Err(anyhow!("{}{}", tr!("No audio in: "), name));
    }
    let hash = fingerprint(file)?;
    let duration = info.f("duration");
    let has_audio = info.b("hasAudio");
    let mut base = json!({ "path": file, "name": name, "duration": duration, "hasAudio": has_audio, "width": info.get("width"), "height": info.get("height"),
        "hdr": info.s("hdr"), "vcodec": info.s("vcodec"), "pix": info.s("pix"), "interlaced": info.b("interlaced"), "hash": hash });
    let cache = cache_dir();
    if kind == "audio" || image {
        // audio & small photos are quick to process directly
        let proxy = cache.join(format!("{hash}{}", if image { ".mp4" } else { ".mp3" }));
        if !proxy.exists() {
            let part = part_of(&proxy);
            if image { media::make_image_proxy(file, &part.to_string_lossy()).await?; } else { media::make_vo_proxy(file, &part.to_string_lossy()).await?; }
            std::fs::rename(&part, &proxy)?;
        }
        let ps = proxy.to_string_lossy().to_string();
        base["proxy"] = json!(ps);
        base["proxyUrl"] = json!(file_url(&proxy));
        if image {
            base["image"] = json!(true);
            let sprite = cache.join(format!("{hash}.strip.jpg"));
            let sp = sprite.to_string_lossy().to_string();
            let p2 = ps.clone();
            let mut meta = cached(&format!("{hash}.strip.json"), || async move { media::filmstrip(&p2, duration, &sp, false).await }).await?;
            meta["url"] = json!(file_url(&sprite));
            base["strip"] = meta;
        }
        if has_audio {
            let raw = cache.join(format!("{hash}.raw")).to_string_lossy().to_string();
            let p2 = ps.clone();
            base["peaks"] = cached(&format!("{hash}.peaks.json"), || async move { media::peaks(&p2, &raw, false).await }).await?;
        }
        return Ok(base);
    }
    let own = cache.join(format!("{hash}.mp4"));
    let direct = !own.exists() && playable(file, &info);
    let proxy = if direct { PathBuf::from(file) } else { own };
    let sprite = cache.join(format!("{hash}.strip.jpg"));
    let strip_meta = read_json(&cache.join(format!("{hash}.strip.json")));
    let peaks_hit = read_json(&cache.join(format!("{hash}.peaks.json")));
    let ready = proxy.exists();
    base["proxy"] = json!(proxy.to_string_lossy());
    base["proxyUrl"] = if ready { json!(file_url(&proxy)) } else { Value::Null };
    base["pending"] = json!(!ready);
    base["strip"] = match &strip_meta {
        Some(m) if sprite.exists() => { let mut m = m.clone(); m["url"] = json!(file_url(&sprite)); m }
        _ => Value::Null,
    };
    if let Some(p) = &peaks_hit {
        base["peaks"] = p.clone();
    }
    if !ready || base["strip"].is_null() || (has_audio && peaks_hit.is_none()) {
        let (file, hash2, hdr, inter) = (file.to_string(), hash.clone(), info.s("hdr"), info.b("interlaced"));
        bg_prepare(hash.clone(), async move {
            let say = |text: &str, progress: Option<f64>| {
                media_send(json!({ "hash": hash2, "text": text, "progress": progress }));
                if let Some(r) = &report { r(text, progress); }
            };
            let res: Result<()> = async {
                let ps = proxy.to_string_lossy().to_string();
                if !proxy.exists() {
                    let part = part_of(&proxy);
                    let label = tr!("Preparing preview…");
                    let mut cb = |t: f64| say(&label, Some(t / duration));
                    media::make_proxy(&file, &part.to_string_lossy(), has_audio, &mut cb, &hdr, true, inter).await?;
                    std::fs::rename(&part, &proxy)?;
                    media_send(json!({ "hash": hash2, "proxy": ps, "proxyUrl": file_url(&proxy), "pending": false }));
                }
                say(&tr!("Creating timeline thumbnails…"), None);
                let sp = sprite.to_string_lossy().to_string();
                let p2 = ps.clone();
                let mut meta = cached(&format!("{hash2}.strip.json"), || async move { media::filmstrip(&p2, duration, &sp, true).await }).await?;
                meta["url"] = json!(format!("{}?v={}", file_url(&sprite), now_ms() as u64));
                media_send(json!({ "hash": hash2, "strip": meta }));
                if has_audio {
                    let raw = cache_dir().join(format!("{hash2}.raw")).to_string_lossy().to_string();
                    let p3 = ps.clone();
                    let pk = cached(&format!("{hash2}.peaks.json"), || async move { media::peaks(&p3, &raw, true).await }).await?;
                    media_send(json!({ "hash": hash2, "peaks": pk }));
                }
                media_send(json!({ "hash": hash2, "text": "", "done": true }));
                Ok(())
            }
            .await;
            if let Err(e) = res {
                media_send(json!({ "hash": hash2, "error": e.to_string() }));
            }
        });
    }
    Ok(base)
}

/// folders (e.g. camera cards: PRIVATE/AVCHD/BDMV/STREAM) -> every media file inside, sorted by name
pub fn expand_paths(paths: &[Value]) -> Value {
    static EXT: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\.(mp4|mov|mkv|avi|webm|m4v|3gp|mts|m2ts|m2t|ts|mpg|mpeg|wmv|flv|jpe?g|png|webp|bmp)$").unwrap());
    static OWN: Lazy<Regex> = Lazy::new(|| Regex::new(r"[\\/]\.clipai-").unwrap());
    fn walk(p: &Path, depth: u32, out: &mut Vec<String>) {
        let Ok(st) = std::fs::metadata(p) else { return };
        let s = p.to_string_lossy().to_string();
        if st.is_file() {
            if EXT.is_match(&s) && !OWN.is_match(&s) { out.push(s); }
            return;
        }
        if st.is_dir() && depth < 6 {
            let mut names: Vec<String> = std::fs::read_dir(p).map(|r| r.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
            names.sort();
            for n in names {
                if !n.starts_with('.') { walk(&p.join(n), depth + 1, out); }
            }
        }
    }
    let mut out = vec![];
    for p in paths {
        if let Some(s) = p.as_str() { walk(Path::new(s), 0, &mut out); }
    }
    json!(out)
}

/// preview: light (480p proxy), medium (720p), sharp (1080p or the original file if it plays directly)
pub async fn preview_make(clip: Value, quality: &str, report: Reporter) -> Result<Value> {
    if quality == "ringan" || clip.b("image") {
        return Ok(clip["proxyUrl"].clone());
    }
    let path = clip.s("path");
    if !Path::new(&path).exists() {
        return Ok(clip["proxyUrl"].clone());
    }
    let info = if clip.get("vcodec").is_some() { clip.clone() } else {
        let mut c = clip.clone();
        if let (Some(o), Value::Object(p)) = (c.as_object_mut(), media::probe(&path).await?) { o.extend(p); }
        c
    };
    if quality == "jernih" && playable(&path, &info) {
        return Ok(json!(file_url(Path::new(&path))));
    }
    let side = if quality == "jernih" { 1920 } else { 1280 };
    let out = cache_dir().join(format!("{}.v{side}.mp4", clip.s("hash")));
    if !out.exists() {
        let part = part_of(&out);
        let label = tr!("Preparing preview {0}: {1}…", if quality == "jernih" { tr!("sharp") } else { tr!("medium") }, file_name(&path));
        let dur = info.f("duration").max(1.0);
        let mut cb = |t: f64| report(&label, Some(t / dur));
        media::make_view(&path, &part.to_string_lossy(), side, if quality == "jernih" { 21 } else { 24 }, info.b("hasAudio"), &info.s("hdr"), info.b("interlaced"), &mut cb).await?;
        std::fs::rename(&part, &out)?;
    }
    Ok(json!(file_url(&out)))
}

pub async fn thumb_of(clip: &Value, t: f64) -> Result<String> {
    let f = cache_dir().join(format!("{}.t{}.jpg", clip.s("hash"), (t * 10.0).round() as i64));
    if !f.exists() {
        media::run(args!["-ss", num(t), "-i", src_of(clip), "-frames:v", "1", "-vf", "scale=360:-2", "-q:v", "5", f.to_string_lossy()]).await?;
    }
    Ok(format!("data:image/jpeg;base64,{}", B64.encode(std::fs::read(&f)?)))
}

// ---------- sound effects (generated with ffmpeg, no copyrighted files) ----------
pub async fn sfx_files() -> Result<Value> {
    let sfx: [(&str, Vec<String>); 3] = [
        ("whoosh", args!["-f", "lavfi", "-i", "anoisesrc=d=0.6:c=pink:a=0.6:r=48000", "-af", "highpass=f=350,lowpass=f=6000,volume='if(lt(t,0.32),t/0.32,max(0,(0.6-t)/0.28))':eval=frame,aecho=0.6:0.5:40:0.25"]),
        ("pop", args!["-f", "lavfi", "-i", "aevalsrc='0.9*sin(2*PI*(650+1600*exp(-30*t))*t)*exp(-26*t)':d=0.2:s=48000"]),
        ("ding", args!["-f", "lavfi", "-i", "aevalsrc='0.45*(sin(2*PI*1318*t)+0.45*sin(2*PI*2637*t)+0.2*sin(2*PI*3951*t))*exp(-5*t)':d=1:s=48000"]),
    ];
    let mut out = serde_json::Map::new();
    for (k, a) in sfx {
        let f = cache_dir().join(format!("sfx-{k}-v1.wav"));
        if !f.exists() {
            let mut a = a.clone();
            a.extend(args!["-ac", "2", f.to_string_lossy()]);
            media::run_bg(a).await?;
        }
        out.insert(k.into(), json!({ "path": f.to_string_lossy(), "url": file_url(&f) }));
    }
    Ok(Value::Object(out))
}

/// one full-resolution frame from the original file (for the cover)
pub async fn frame_at(file: &str, t: f64) -> Result<Value> {
    let f = temp_dir().join(format!("clipai-frame-{}.jpg", now_ms() as u64));
    media::run_bg(args!["-ss", num(t.max(0.0)), "-i", file, "-frames:v", "1", "-q:v", "2", "-vf", "bwdif=deint=interlaced,scale='min(iw,2160)':-2", f.to_string_lossy()]).await?;
    let data = format!("data:image/jpeg;base64,{}", B64.encode(std::fs::read(&f)?));
    let _ = std::fs::remove_file(&f);
    Ok(json!(data))
}

pub fn data_url_bytes(u: &str) -> Result<Vec<u8>> {
    let b = u.split_once(',').map(|x| x.1).ok_or_else(|| anyhow!("bad data URL"))?;
    Ok(B64.decode(b)?)
}

pub fn save_image(file: &str, data_url: &str) -> Result<Value> {
    let out = free_name(Path::new(file));
    if let Some(d) = out.parent() { std::fs::create_dir_all(d)?; }
    std::fs::write(&out, data_url_bytes(data_url)?)?;
    Ok(json!(out.to_string_lossy()))
}

pub fn logo_read(file: &str) -> Result<Value> {
    let ext = Path::new(file).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mime = if ext == "jpg" { "jpeg".to_string() } else { ext };
    Ok(json!(format!("data:image/{mime};base64,{}", B64.encode(std::fs::read(file)?))))
}

// ---------- settings ----------
pub fn settings_get() -> Value {
    let s = get_settings();
    json!({ "planner": s.planner, "model": s.model, "hasGemini": !s.gemini_key.is_empty(), "hasDattio": !s.dattio.key.is_empty(), "dattioBase": s.dattio.base, "dattioModel": s.dattio.model })
}
pub fn clean_key(k: &str) -> String {
    static RE: Lazy<Regex> = Lazy::new(|| Regex::new("[\\s\"'`\u{200B}-\u{200D}\u{FEFF}]").unwrap());
    static BEARER: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^Bearer:?").unwrap());
    BEARER.replace(&RE.replace_all(k, ""), "").to_string()
}
pub fn settings_save(v: &Value) -> Result<()> {
    let mut s = read_json(&settings_file()).unwrap_or(json!({}));
    if !s.is_object() { s = json!({}); }
    if !v.s("geminiKey").is_empty() { s["key"] = json!(secret::encrypt(&clean_key(&v.s("geminiKey")))?); }
    if !v.s("dattioKey").is_empty() { s["dattioKey"] = json!(secret::encrypt(&clean_key(&v.s("dattioKey")))?); }
    if v.b("removeGemini") { s.as_object_mut().unwrap().remove("key"); }
    s["planner"] = v["planner"].clone();
    s["model"] = v["model"].clone();
    s["dattioBase"] = json!(v.s("dattioBase").trim());
    s["dattioModel"] = json!(v.s("dattioModel").trim());
    write_json(&settings_file(), &s)
}
pub fn lang_set(l: &str) -> Result<()> {
    let mut s = read_json(&settings_file()).unwrap_or(json!({}));
    if !s.is_object() { s = json!({}); }
    s["lang"] = json!(if l == "id" { "id" } else { "en" });
    write_json(&settings_file(), &s)?;
    if let Some(app) = APP.get() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            app.restart();
        });
    }
    Ok(())
}

// ---------- projects ----------
pub fn proj_dir() -> PathBuf {
    let d = data_dir().join("proyek");
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn proj_path(id: &str) -> PathBuf {
    static RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^\w-]").unwrap());
    proj_dir().join(format!("{}.json", RE.replace_all(id, "")))
}
pub fn proj_list() -> Value {
    let mut list: Vec<Value> = std::fs::read_dir(proj_dir()).map(|r| r.filter_map(|e| e.ok()).map(|e| e.path())
        .filter(|p| p.extension().map_or(false, |x| x == "json"))
        .filter_map(|p| read_json(&p))
        .filter(|v| v.is_object())
        .map(|mut v| { v.as_object_mut().unwrap().remove("data"); v })
        .collect()).unwrap_or_default();
    list.sort_by(|a, b| b.f("created").partial_cmp(&a.f("created")).unwrap_or(std::cmp::Ordering::Equal));
    json!(list)
}

// ---------- shell ----------
pub fn open_url(u: &str) {
    let _ = open::that_detached(u);
}
pub fn reveal(file: &str) {
    #[cfg(windows)]
    {
        let mut c = std::process::Command::new("explorer");
        c.arg(format!("/select,{file}"));
        let _ = c.spawn();
    }
    #[cfg(not(windows))]
    {
        if let Some(d) = Path::new(file).parent() { let _ = open::that_detached(d); }
    }
}
