//! Extra tools downloaded once on first use:
//! - Speed Pack: the NVIDIA graphics card (CUDA) build of whisper.cpp, from the official github.com/ggml-org/whisper.cpp releases
//! - YouTube downloader: yt-dlp (github.com/yt-dlp/yt-dlp, Unlicense) + Deno (github.com/denoland/deno, MIT) for YouTube
use crate::app::Reporter;
use crate::util::*;
use anyhow::{anyhow, Result};
use futures_util::StreamExt;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub fn client() -> reqwest::Client {
    static C: Lazy<reqwest::Client> = Lazy::new(|| reqwest::Client::builder().user_agent("ClipAI").build().unwrap());
    C.clone()
}

fn mbf(n: f64) -> String {
    format!("{:.0}", n / 1e6)
}

// the same download runs only once even if requested twice at the same time
static INFLIGHT: Lazy<Mutex<HashSet<PathBuf>>> = Lazy::new(Default::default);

pub async fn download(url: &str, file: &Path, label: &str, report: Option<Reporter>) -> Result<PathBuf> {
    loop {
        let mine = INFLIGHT.lock().unwrap().insert(file.to_path_buf());
        if mine {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        if file.exists() && !INFLIGHT.lock().unwrap().contains(file) {
            return Ok(file.to_path_buf());
        }
    }
    let r = download_once(url, file, label, report).await;
    INFLIGHT.lock().unwrap().remove(file);
    r
}

// antivirus often locks new files for a few seconds to scan them: retry
async fn settle(part: &Path, file: &Path, label: &str) -> Result<()> {
    for _ in 0..20 {
        match std::fs::rename(part, file) {
            Ok(_) => return Ok(()),
            Err(e) => {
                if file.exists() && !part.exists() {
                    return Ok(());
                }
                if e.kind() == std::io::ErrorKind::NotFound {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        }
    }
    if file.exists() {
        return Ok(());
    }
    Err(anyhow!("{}", tr!("The file {0} disappeared after downloading. This is usually antivirus (Windows Security) blocking or removing it. Open Windows Security > Virus & threat protection > Protection history, restore the file or allow the folder {1}, then try again.", label, file.parent().unwrap_or(file).display())))
}

async fn download_once(url: &str, file: &Path, label: &str, report: Option<Reporter>) -> Result<PathBuf> {
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d)?;
    }
    let res = client().get(url).send().await.map_err(|e| anyhow!("{} ({e})", tr!("Couldn't download {0} ({1}). Check your internet connection and try again.", label, "network")))?;
    if !res.status().is_success() {
        return Err(anyhow!("{}", tr!("Couldn't download {0} ({1}). Check your internet connection and try again.", label, res.status().as_u16())));
    }
    let total = res.content_length().unwrap_or(0) as f64;
    let part = PathBuf::from(format!("{}.part", file.display()));
    let mut out = std::fs::File::create(&part)?;
    let mut got = 0f64;
    let mut stream = res.bytes_stream();
    let mut last = 0.0;
    let r: Result<()> = async {
        while let Some(chunk) = stream.next().await {
            check_cancel()?;
            let c = chunk?;
            out.write_all(&c)?;
            got += c.len() as f64;
            if let Some(rp) = &report {
                if now_ms() - last > 200.0 {
                    last = now_ms();
                    let tot = if total > 0.0 { format!("/{}", mbf(total)) } else { String::new() };
                    rp(&tr!("Downloading {0} ({1}{2} MB, one time only)…", label, mbf(got), tot), Some(if total > 0.0 { got / total } else { 0.0 }));
                }
            }
        }
        Ok(())
    }
    .await;
    drop(out);
    if let Err(e) = r {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    if total > 0.0 && got < total {
        let _ = std::fs::remove_file(&part);
        return Err(anyhow!("{}", tr!("The download of {0} was interrupted. Please try again.", label)));
    }
    settle(&part, file, label).await?;
    Ok(file.to_path_buf())
}

pub fn unzip(zip: &Path, dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let f = std::fs::File::open(zip)?;
    let mut a = zip::ZipArchive::new(f).map_err(|e| anyhow!("{}{e}", tr!("Couldn't open the zip: ")))?;
    a.extract(dir).map_err(|e| anyhow!("{}{e}", tr!("Couldn't open the zip: ")))?;
    Ok(())
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_file() && e.file_name().to_string_lossy().to_lowercase() == name {
            return Some(p);
        }
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        }
    }
    None
}

// ---------- Speed Pack (NVIDIA graphics card) ----------
pub async fn nvidia() -> Value {
    let r = tokio::time::timeout(std::time::Duration::from_secs(8), run_proc(Path::new("nvidia-smi"), &["--query-gpu=name,driver_version".into(), "--format=csv,noheader".into()], RunOpts { bg: true, keep_stdout: true, ..Default::default() })).await;
    let Ok(Ok(o)) = r else { return Value::Null };
    if o.code != 0 {
        return Value::Null;
    }
    let s = String::from_utf8_lossy(&o.stdout).to_string();
    let first = s.lines().next().unwrap_or("");
    let parts: Vec<&str> = first.split(',').map(|x| x.trim()).collect();
    if parts.is_empty() || parts[0].is_empty() {
        return Value::Null;
    }
    json!({ "name": parts[0], "driver": parts.get(1).copied().unwrap_or("") })
}

pub fn gpu_dir() -> PathBuf {
    alat_dir().join("whisper-gpu")
}
pub fn gpu_status() -> Value {
    let info = read_json(&gpu_dir().join("paket.json"));
    match info {
        Some(i) if gpu_dir().join("whisper-cli.exe").exists() => i,
        _ => Value::Null,
    }
}

async fn find_gpu_build(driver: &str) -> Result<Value> {
    let major: f64 = driver.split('.').take(2).collect::<Vec<_>>().join(".").parse().unwrap_or(0.0);
    let res = client().get("https://api.github.com/repos/ggml-org/whisper.cpp/releases?per_page=30").header("Accept", "application/vnd.github+json").send().await?;
    if !res.status().is_success() {
        return Err(anyhow!("{}", tr!("Couldn't read the whisper.cpp release list on GitHub ({0}).", res.status().as_u16())));
    }
    let releases: Value = res.json().await?;
    // CUDA 12 needs NVIDIA driver 551 or newer; older drivers use CUDA 11.8
    let c12 = Regex::new(r"(?i)cuda-12[\d.]*-x64\.zip$|cublas-12[\d.]*-bin-x64\.zip$").unwrap();
    let c11 = Regex::new(r"(?i)cuda-11[\d.]*-x64\.zip$|cublas-11[\d.]*-bin-x64\.zip$").unwrap();
    let pats = if major >= 551.0 { vec![c12, c11] } else { vec![c11] };
    for re in pats {
        for r in releases.as_array().cloned().unwrap_or_default() {
            for a in r.arr("assets") {
                let n = a.s("name");
                if re.is_match(&n) && n.to_lowercase().starts_with("whisper") && !n.to_lowercase().contains("arm64") {
                    return Ok(json!({ "url": a["browser_download_url"], "name": n, "size": a["size"], "tag": r["tag_name"] }));
                }
            }
        }
    }
    Err(anyhow!("{}", tr!("No whisper.cpp release for NVIDIA graphics cards was found on GitHub right now.")))
}

pub async fn install_gpu(report: Reporter) -> Result<Value> {
    let card = nvidia().await;
    if card.is_null() {
        return Err(anyhow!("{}", tr!("No NVIDIA graphics card detected. The Speed Pack only works on NVIDIA (GeForce/RTX/Quadro) with an up-to-date driver.")));
    }
    report(&tr!("Finding the right Speed Pack…"), Some(0.0));
    let build = find_gpu_build(&card.s("driver")).await?;
    let dir = alat_dir();
    let zip = dir.join("unduhan").join(build.s("name"));
    if !zip.exists() {
        download(&build.s("url"), &zip, &tr!("Speed Pack ({0} MB)", mbf(build.f("size"))), Some(report.clone())).await?;
    }
    report(&tr!("Installing the Speed Pack…"), Some(1.0));
    let tmp = dir.join("whisper-gpu-baru");
    let _ = std::fs::remove_dir_all(&tmp);
    unzip(&zip, &tmp)?;
    let exe = find_file(&tmp, "whisper-cli.exe").ok_or_else(|| anyhow!("{}", tr!("The Speed Pack contents are invalid (whisper-cli.exe is missing).")))?;
    let target = gpu_dir();
    let _ = std::fs::remove_dir_all(&target);
    std::fs::rename(exe.parent().unwrap(), &target)?;
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_file(&zip);
    let info = json!({ "gpu": card["name"], "driver": card["driver"], "asset": build["name"], "tag": build["tag"], "installed": now_ms() });
    std::fs::write(target.join("paket.json"), serde_json::to_string_pretty(&info)?)?;
    Ok(info)
}
pub fn remove_gpu() {
    let _ = std::fs::remove_dir_all(gpu_dir());
}

// ---------- YouTube downloader (yt-dlp) ----------
// testing on Linux: CLIPAI_YTDLP='["python3","-m","yt_dlp"]'
fn yt_override() -> Option<Vec<String>> {
    std::env::var("CLIPAI_YTDLP").ok().and_then(|s| serde_json::from_str(&s).ok())
}
struct Yt {
    exe: Vec<String>,
    deno: Option<String>,
}
static YT_LOCK: Lazy<tokio::sync::Mutex<()>> = Lazy::new(|| tokio::sync::Mutex::new(()));

async fn ensure_yt(report: Option<Reporter>) -> Result<Yt> {
    if let Some(o) = yt_override() {
        return Ok(Yt { exe: o, deno: std::env::var("CLIPAI_DENO").ok() });
    }
    let _g = YT_LOCK.lock().await;
    let dir = alat_dir();
    let yt = dir.join("yt-dlp.exe");
    let deno = dir.join("deno").join("deno.exe");
    let stamp = dir.join("yt-dlp.json");
    if !yt.exists() {
        download("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe", &yt, "yt-dlp", report.clone()).await?;
    }
    if !deno.exists() {
        let zip = dir.join("unduhan").join("deno.zip");
        download("https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip", &zip, &tr!("Deno (for YouTube)"), report.clone()).await?;
        unzip(&zip, deno.parent().unwrap())?;
        let _ = std::fs::remove_file(&zip);
    }
    // YouTube changes often: yt-dlp is updated at least every 3 days
    let st = read_json(&stamp).unwrap_or(json!({}));
    if st.f("updated") == 0.0 || now_ms() - st.f("updated") > 3.0 * 864e5 {
        if let Some(r) = &report {
            r(&tr!("Checking for the latest yt-dlp…"), None);
        }
        match yt_run(&[yt.to_string_lossy().to_string()], &["-U".into()], quiet(), 120, None).await {
            Err(e) if is_cancel(&e) => return Err(e),
            _ => {}
        }
        let _ = std::fs::write(&stamp, json!({ "updated": now_ms() }).to_string());
    }
    Ok(Yt { exe: vec![yt.to_string_lossy().to_string()], deno: Some(deno.to_string_lossy().to_string()) })
}

/// run yt-dlp with a time limit; each output line goes to on_line. job: a background download, cancelled on its own
async fn yt_run(exe: &[String], args: &[String], on_line: Arc<dyn Fn(&str) + Send + Sync>, timeout_s: u64, job: Option<&Job>) -> Result<String> {
    if timeout_s == 0 {
        return yt_run_live(exe, args, on_line, job).await;
    }
    match tokio::time::timeout(std::time::Duration::from_secs(timeout_s), yt_run_live(exe, args, on_line, job)).await {
        Ok(r) => r,
        Err(_) => Err(anyhow!("{}", explain("timed out"))),
    }
}
fn quiet() -> Arc<dyn Fn(&str) + Send + Sync> {
    Arc::new(|_| {})
}

// streaming line callback version: lines are delivered as they arrive (for progress)
async fn yt_run_live(exe: &[String], args: &[String], on_line: Arc<dyn Fn(&str) + Send + Sync>, job: Option<&Job>) -> Result<String> {
    let mut all: Vec<String> = exe[1..].to_vec();
    all.extend_from_slice(args);
    let mut obuf = String::new();
    let mut ebuf = String::new();
    let mut out = String::new();
    let f1 = on_line.clone();
    let mut on_o = |s: &str| {
        out.push_str(s);
        obuf.push_str(s);
        let mut ls: Vec<String> = obuf.split(|c| c == '\n' || c == '\r').map(|x| x.to_string()).collect();
        obuf = ls.pop().unwrap_or_default();
        for l in ls {
            f1(&l);
        }
    };
    let f2 = on_line.clone();
    let mut on_e = |s: &str| {
        ebuf.push_str(s);
        let mut ls: Vec<String> = ebuf.split(|c| c == '\n' || c == '\r').map(|x| x.to_string()).collect();
        ebuf = ls.pop().unwrap_or_default();
        for l in ls.into_iter().filter(|l| !l.is_empty()) {
            f2(&l);
        }
    };
    let r = run_proc(Path::new(&exe[0]), &all, RunOpts { bg: job.is_some(), on_out: Some(&mut on_o), on_err: Some(&mut on_e), job, ..Default::default() }).await;
    if !obuf.is_empty() {
        on_line(&obuf);
    }
    let o = r.map_err(|e| if is_cancel(&e) { e } else { anyhow!("{}{e}", tr!("yt-dlp failed to run: ")) })?;
    if o.code == 0 {
        return Ok(out);
    }
    if job.map_or(is_cancelled(), |j| j.is_cancelled()) {
        return Err(cancelled_err());
    }
    let errs: Vec<&str> = o.stderr.lines().collect();
    let msg = errs.iter().rev().find(|l| l.to_lowercase().contains("error")).or(errs.iter().rev().find(|l| !l.is_empty())).map(|s| s.to_string()).unwrap_or(format!("code {}", o.code));
    static E: Lazy<Regex> = Lazy::new(|| Regex::new(r"^.*?ERROR:\s*").unwrap());
    Err(anyhow!("{}", explain(&E.replace(&msg, ""))))
}

fn explain(msg: &str) -> String {
    let m = |p: &str| Regex::new(&format!("(?i){p}")).unwrap().is_match(msg);
    if m("Sign in to confirm|not a bot") {
        return tr!("YouTube is asking this network to confirm it's \"not a bot\". Try again in a little while or use a different network.");
    }
    if m("Private video|members-only|Join this channel") {
        return tr!("This video is private or members-only and can't be downloaded.");
    }
    if m("age|confirm your age") {
        return tr!("This video is age-restricted and requires a YouTube login, so it can't be downloaded here.");
    }
    if m("Unsupported URL|is not a valid URL") {
        return tr!("Link not recognized. Paste the full YouTube video link.");
    }
    if m("Video unavailable") {
        return tr!("Video unavailable (removed, blocked in this region, or the link is wrong).");
    }
    if m("getaddrinfo|Unable to download webpage|timed out") {
        return tr!("Couldn't connect to YouTube. Check your internet connection and try again.");
    }
    format!("yt-dlp: {}", head(msg, 300))
}

fn base_args(t: &Yt) -> Vec<String> {
    let mut a: Vec<String> = ["--no-playlist", "--no-warnings", "--encoding", "utf-8"].iter().map(|s| s.to_string()).collect();
    if let Some(d) = &t.deno {
        a.push("--js-runtimes".into());
        a.push(format!("deno:{d}"));
    }
    a
}

// selector: prefer H.264 + AAC (lightest to play & process); above 1080p YouTube only has VP9/AV1
fn selector(h: i64) -> String {
    if h <= 0 {
        return "bv*+ba[ext=m4a]/bv*+ba/b".into();
    }
    let v = [format!("[height={h}][vcodec^=avc1]"), format!("[height={h}][vcodec^=vp9]"), format!("[height={h}][vcodec^=vp09]"), format!("[height={h}]"), format!("[height<={h}][vcodec^=avc1]"), format!("[height<={h}]")];
    let mut list: Vec<String> = v.iter().map(|f| format!("bv*{f}+ba[ext=m4a]")).collect();
    list.push(format!("bv*[height<={h}]+ba"));
    list.push(format!("b[height<={h}]"));
    list.push("b".into());
    list.join("/")
}

/// yt-dlp log lines -> human-readable status
fn stage(line: &str) -> Option<String> {
    let l = line.trim_start();
    let m = |p: &str| Regex::new(&format!("(?i){p}")).unwrap().is_match(l);
    if m(r"^\[youtube\].*Downloading webpage") {
        return Some(tr!("Opening the video page…"));
    }
    if m(r"^\[youtube\].*(player|API JSON)") {
        return Some(tr!("Reading YouTube player data…"));
    }
    if m(r"^\[youtube\].*(challenge|n sig|nsig|js)") || m(r"^\[jsc") {
        return Some(tr!("Solving YouTube's protection…"));
    }
    if m(r"^\[info\].*Downloading") {
        return Some(tr!("Preparing download…"));
    }
    if m(r"^\[download\] Destination") {
        return Some(tr!("Starting download…"));
    }
    if m(r"^\[(Merger|VideoRemuxer|FixupM4a)\]") {
        return Some(tr!("Merging video and audio…"));
    }
    None
}

fn info_dir() -> PathBuf {
    alat_dir().join("info")
}

pub async fn yt_info(url: &str, report: Reporter) -> Result<Value> {
    let t = ensure_yt(Some(report.clone())).await?;
    report(&tr!("Reading video info…"), None);
    let mut args = base_args(&t);
    args.extend(["--verbose".to_string(), "-J".into(), url.to_string()]);
    let r2 = report.clone();
    let out = yt_run(&t.exe, &args, Arc::new(move |l: &str| {
        if let Some(m) = stage(l) {
            r2(&m, None);
        }
    }), 180, None).await?;
    let j: Value = serde_json::from_str(&out)?;
    let _ = std::fs::create_dir_all(info_dir());
    let _ = std::fs::write(info_dir().join(format!("{}.json", j.s("id"))), json!({ "t": now_ms(), "j": j }).to_string());
    if j.s("_type") == "playlist" {
        return Err(anyhow!("{}", tr!("This is a playlist link. Paste a link to a single video.")));
    }
    let dur = j.f("duration");
    let size_of = |f: &Value| -> f64 {
        let s = f.f("filesize");
        if s > 0.0 { return s; }
        let a = f.f("filesize_approx");
        if a > 0.0 { return a; }
        if f.f("tbr") > 0.0 && dur > 0.0 { f.f("tbr") * 125.0 * dur } else { 0.0 }
    };
    let family = |v: &str| -> String {
        if v.starts_with("avc1") { "H.264".into() } else if v.starts_with("vp9") || v.starts_with("vp09") { "VP9".into() } else if v.starts_with("av01") { "AV1".into() } else if ["hev1", "hvc1", "hevc"].iter().any(|p| v.starts_with(p)) { "HEVC".into() } else { v.split('.').next().unwrap_or("").to_uppercase() }
    };
    let usable = |f: &Value| !f.s("format_note").to_lowercase().contains("premium") && !f.s("protocol").contains("m3u8") && !f.s("protocol").contains("mhtml") && f.s("ext") != "mhtml";
    let formats = j.arr("formats");
    let none = |s: String| s.is_empty() || s == "none";
    let mut audio: Vec<&Value> = formats.iter().filter(|f| none(f.s("vcodec")) && !none(f.s("acodec")) && usable(f) && !f.s("format_id").to_lowercase().contains("drc")).collect();
    let abr = |a: &Value| if a.f("abr") > 0.0 { a.f("abr") } else { a.f("tbr") };
    let mut m4a: Vec<&Value> = audio.iter().copied().filter(|a| a.s("ext") == "m4a").collect();
    m4a.sort_by(|a, b| abr(b).partial_cmp(&abr(a)).unwrap());
    audio.sort_by(|a, b| b.f("abr").partial_cmp(&a.f("abr")).unwrap());
    let best_audio = m4a.first().copied().or(audio.first().copied());
    let a_size = best_audio.map(size_of).unwrap_or(0.0);
    let mut groups: Vec<(String, Value)> = vec![];
    for f in formats.iter().filter(|f| !none(f.s("vcodec")) && f.f("height") >= 240.0 && usable(f)) {
        let dr = f.s("dynamic_range");
        let key = format!("{}|{}|{}", f.f("height"), family(&f.s("vcodec")), if !dr.is_empty() && dr != "SDR" { "HDR" } else { "" });
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => {
                if f.f("tbr") > g.1.f("tbr") {
                    g.1 = f.clone();
                }
            }
            None => groups.push((key, f.clone())),
        }
    }
    let order = |c: &str| match c { "H.264" => 0, "VP9" => 1, "AV1" => 2, "HEVC" => 3, _ => 9 };
    let mut options: Vec<Value> = groups.iter().map(|(_, v)| {
        let fam = family(&v.s("vcodec"));
        let dr = v.s("dynamic_range");
        let hdr = !dr.is_empty() && dr != "SDR";
        let merged = !none(v.s("acodec"));
        let size = size_of(v) + if merged { 0.0 } else { a_size };
        let id = if merged { v.s("format_id") } else { format!("{}+{}", v.s("format_id"), best_audio.map(|a| a.s("format_id")).unwrap_or("ba".into())) };
        let approx = !(v.f("filesize") > 0.0 && (merged || best_audio.map_or(false, |a| a.f("filesize") > 0.0)));
        json!({ "id": id, "videoId": v.s("format_id"), "height": v.f("height"), "fps": v.f("fps").round(), "codec": fam, "hdr": hdr, "source": v.s("ext"),
            "size": size, "mbps": if size > 0.0 && dur > 0.0 { json!(fix(size * 8.0 / dur / 1e6, 1)) } else { Value::Null }, "approx": approx })
    }).collect();
    options.sort_by(|a, b| {
        b.f("height").partial_cmp(&a.f("height")).unwrap()
            .then(order(&a.s("codec")).cmp(&order(&b.s("codec"))))
            .then(a.b("hdr").cmp(&b.b("hdr")))
    });
    let mut thumb = String::new();
    let tu = j.s("thumbnail");
    if !tu.is_empty() {
        if let Ok(r) = client().get(&tu).send().await {
            if r.status().is_success() {
                let ct = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("image/jpeg").to_string();
                if let Ok(b) = r.bytes().await {
                    use base64::Engine;
                    thumb = format!("data:{ct};base64,{}", base64::engine::general_purpose::STANDARD.encode(&b));
                }
            }
        }
    }
    let uploader = if !j.s("uploader").is_empty() { j.s("uploader") } else { j.s("channel") };
    Ok(json!({ "id": j["id"], "title": j["title"], "uploader": uploader, "duration": dur, "url": if j.s("webpage_url").is_empty() { url.to_string() } else { j.s("webpage_url") },
        "options": options, "thumb": thumb, "live": j.b("is_live"),
        "audio": best_audio.map(|a| json!({ "codec": a.s("acodec").split('.').next().unwrap_or(""), "kbps": abr(a).round() })) }))
}

fn safe_name(t: &str) -> String {
    static BAD: Lazy<Regex> = Lazy::new(|| Regex::new(r#"[\\/:*?"<>|\x00-\x1f]"#).unwrap());
    static SP: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());
    let s = SP.replace_all(&BAD.replace_all(t, ""), " ").trim().to_string();
    let s = head(&s, 90);
    if s.is_empty() { "video".into() } else { s }
}
fn mb(n: f64) -> String {
    if n >= 1e9 {
        let s = format!("{:.2} GB", n / 1e9);
        if lang() == "id" { s.replace('.', ",") } else { s }
    } else {
        format!("{} MB", (n / 1e6).round())
    }
}

fn headers_of(j: &Value, f: &Value) -> reqwest::header::HeaderMap {
    let mut h = reqwest::header::HeaderMap::new();
    for src in [&j["http_headers"], &f["http_headers"]] {
        if let Some(o) = src.as_object() {
            for (k, v) in o {
                if let (Ok(name), Some(val)) = (reqwest::header::HeaderName::from_bytes(k.as_bytes()), v.as_str()) {
                    if let Ok(val) = reqwest::header::HeaderValue::from_str(val) {
                        h.insert(name, val);
                    }
                }
            }
        }
    }
    h
}

// file size from the server (byte 0 only, because some servers refuse HEAD)
async fn remote_size(url: &str, h: &reqwest::header::HeaderMap) -> Result<(f64, bool)> {
    let r = client().get(url).headers(h.clone()).header("Range", "bytes=0-0").send().await?;
    let st = r.status().as_u16();
    if st == 403 || st == 410 {
        return Err(anyhow!("{}", tr!("server refused ({0})", st)));
    }
    let cr = r.headers().get("content-range").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let size = Regex::new(r"/(\d+)").unwrap().captures(&cr).map(|c| c[1].parse().unwrap_or(0.0)).unwrap_or(r.content_length().unwrap_or(0) as f64);
    Ok((size, st == 206))
}

/// download one file over many connections at once (8 MB chunks), like a download manager
async fn ranged(url: &str, h: &reqwest::header::HeaderMap, file: &Path, size: u64, on_bytes: Arc<dyn Fn(i64) + Send + Sync>, job: &Job, workers: usize, chunk: u64) -> Result<()> {
    let fd = Arc::new(Mutex::new(std::fs::File::create(file)?));
    let mut pieces = vec![];
    let mut a = 0;
    while a < size {
        pieces.push((a, (a + chunk).min(size) - 1));
        a += chunk;
    }
    let next = Arc::new(Mutex::new(0usize));
    let failed: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let fatal = |e: &str| e.contains(&tr!("server refused ({0})", "")[..tr!("server refused ({0})", "").len().saturating_sub(1)]);
    let one = |a: u64, b: u64| {
        let (fd, on_bytes, failed) = (fd.clone(), on_bytes.clone(), failed.clone());
        async move {
            let mut attempt = 0;
            loop {
                let mut got: i64 = 0;
                let r: Result<()> = async {
                    let r = client().get(url).headers(h.clone()).header("Range", format!("bytes={a}-{b}")).send().await?;
                    let st = r.status().as_u16();
                    if st == 403 || st == 404 || st == 410 {
                        return Err(anyhow!("{}", tr!("server refused ({0})", st)));
                    }
                    if st != 206 && !(st == 200 && a == 0 && b == size - 1) {
                        return Err(anyhow!("{}", tr!("server responded {0}", st)));
                    }
                    let mut pos = a;
                    let mut s = r.bytes_stream();
                    while let Some(c) = s.next().await {
                        if job.is_cancelled() || failed.lock().unwrap().is_some() {
                            return Err(cancelled_err());
                        }
                        let c = c?;
                        {
                            let mut f = fd.lock().unwrap();
                            f.seek(SeekFrom::Start(pos))?;
                            f.write_all(&c)?;
                        }
                        pos += c.len() as u64;
                        got += c.len() as i64;
                        on_bytes(c.len() as i64);
                    }
                    if pos != b + 1 {
                        return Err(anyhow!("{}", tr!("incomplete chunk")));
                    }
                    Ok(())
                }
                .await;
                match r {
                    Ok(_) => return Ok(()),
                    Err(e) => {
                        on_bytes(-got);
                        let msg = e.to_string();
                        if job.is_cancelled() || failed.lock().unwrap().is_some() || is_cancel(&e) || fatal(&msg) || attempt >= 4 {
                            return Err(e);
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(700 * (attempt + 1))).await;
                        attempt += 1;
                    }
                }
            }
        }
    };
    let n = workers.min(pieces.len()).max(1);
    let tasks = (0..n).map(|_| {
        let (next, failed, pieces) = (next.clone(), failed.clone(), &pieces);
        let one = &one;
        async move {
            loop {
                let i = {
                    let mut g = next.lock().unwrap();
                    if *g >= pieces.len() || failed.lock().unwrap().is_some() {
                        break;
                    }
                    *g += 1;
                    *g - 1
                };
                let (a, b) = pieces[i];
                if let Err(e) = one(a, b).await {
                    let mut f = failed.lock().unwrap();
                    if f.is_none() {
                        *f = Some(e.to_string());
                    }
                    break;
                }
            }
        }
    });
    futures_util::future::join_all(tasks).await;
    let f = failed.lock().unwrap().clone();
    match f {
        Some(e) => Err(anyhow!("{e}")),
        None => Ok(()),
    }
}

/// fast path: file URLs from yt-dlp, downloaded by us over 8 connections and merged with ffmpeg
async fn fast_download(t: &Yt, o: &Value, report: &Reporter, job: &Job) -> Result<Option<PathBuf>> {
    let (url, format, id, folder) = (o.s("url"), o.s("format"), o.s("id"), PathBuf::from(o.s("folder")));
    let mut j: Option<Value> = None;
    if let Some(c) = read_json(&info_dir().join(format!("{id}.json"))) {
        if now_ms() - c.f("t") < 3.0 * 3600e3 {
            j = Some(c["j"].clone());
        }
    }
    if j.is_none() {
        report(&tr!("Reading video info from YouTube…"), Some(0.0));
        let mut args = base_args(t);
        args.extend(["--verbose".to_string(), "-J".into(), url.clone()]);
        let r2 = report.clone();
        let out = yt_run(&t.exe, &args, Arc::new(move |l: &str| {
            if let Some(m) = stage(l) {
                r2(&m, Some(0.0));
            }
        }), 180, Some(job)).await?;
        j = Some(serde_json::from_str(&out)?);
    }
    let j = j.unwrap();
    let ids: Vec<&str> = format.split('+').filter(|s| !s.is_empty()).collect();
    let formats = j.arr("formats");
    let fmts: Vec<Value> = ids.iter().filter_map(|x| formats.iter().find(|f| f.s("format_id") == *x).cloned()).collect();
    if fmts.is_empty() || fmts.len() != ids.len() || fmts.iter().any(|f| !["http", "https"].contains(&f.s("protocol").as_str()) || f.s("url").is_empty()) {
        return Ok(None);
    }
    report(&tr!("Contacting the video server…"), Some(0.0));
    let mut sizes = vec![];
    let mut can_range = vec![];
    for f in &fmts {
        if f.f("filesize") > 0.0 {
            sizes.push(f.f("filesize") as u64);
            can_range.push(true);
            continue;
        }
        let (s, r) = remote_size(&f.s("url"), &headers_of(&j, f)).await?;
        sizes.push(s as u64);
        can_range.push(r);
    }
    if sizes.iter().any(|n| *n == 0) {
        return Ok(None);
    }
    let total: u64 = sizes.iter().sum();
    let got = Arc::new(AtomicU64::new(0));
    let stats = Arc::new(Mutex::new((now_ms(), 0f64, 0f64, 0f64))); // lastT, lastGot, speed, shown
    let multi = can_range.iter().all(|x| *x);
    let rp = report.clone();
    let g2 = got.clone();
    let on_bytes: Arc<dyn Fn(i64) + Send + Sync> = Arc::new(move |n: i64| {
        let g = if n >= 0 { g2.fetch_add(n as u64, Ordering::SeqCst) + n as u64 } else { g2.fetch_sub((-n) as u64, Ordering::SeqCst) - (-n) as u64 } as f64;
        let now = now_ms();
        let mut s = stats.lock().unwrap();
        if now - s.0 >= 700.0 {
            let inst = (g - s.1) / ((now - s.0) / 1000.0);
            s.2 = if s.2 != 0.0 { s.2 * 0.6 + inst * 0.4 } else { inst };
            s.0 = now;
            s.1 = g;
        }
        if now - s.3 >= 300.0 {
            s.3 = now;
            let tot = total as f64;
            let left = if s.2 > 0.0 { (tot - g) / s.2 } else { 0.0 };
            let left_s = if left > 0.0 {
                tr!(" · {0} left", if left >= 90.0 { format!("{}{}", (left / 60.0).round(), tr!(" min")) } else { format!("{}{}", left.round(), tr!(" sec")) })
            } else {
                String::new()
            };
            rp(&tr!("{0} of {1} · {2}% · {3} MB/s{4} · {5}", mb(g), mb(tot), fixs(g / tot * 100.0, 1), fixs(s.2 / 1e6, 1), left_s, if multi { tr!("multiple connections") } else { tr!("single connection") }), Some((g / tot * 0.97).min(0.97)));
        }
    });
    let tmp = folder.join(format!(".clipai-{}", j.s("id")));
    std::fs::create_dir_all(&tmp)?;
    let r: Result<PathBuf> = async {
        let files: Vec<PathBuf> = fmts.iter().enumerate().map(|(k, f)| tmp.join(format!("{k}.{}", if f.s("ext").is_empty() { "bin".into() } else { f.s("ext") }))).collect();
        // video (large) on 8 connections, audio on 2, running at the same time; no range support: one connection
        let jobs = fmts.iter().enumerate().map(|(k, f)| {
            let h = headers_of(&j, f);
            let (file, size, ob) = (files[k].clone(), sizes[k], on_bytes.clone());
            let video = !none_str(&f.s("vcodec"));
            let url = f.s("url");
            let range = can_range[k];
            async move {
                if range {
                    ranged(&url, &h, &file, size, ob, job, if video { 8 } else { 2 }, 8 << 20).await
                } else {
                    ranged(&url, &h, &file, size, ob, job, 1, size).await
                }
            }
        });
        for r in futures_util::future::join_all(jobs).await {
            r?;
        }
        report(&tr!("Merging video and audio…"), Some(0.98));
        let out = free_name(&folder.join(format!("{} [{}].mp4", safe_name(&j.s("title")), j.s("id"))));
        let mut a: Vec<String> = vec!["-y".into()];
        for f in &files {
            a.push("-i".into());
            a.push(f.to_string_lossy().to_string());
        }
        if fmts.len() > 1 {
            a.extend(["-map", "0:v:0", "-map", "1:a:0"].iter().map(|s| s.to_string()));
        } else {
            a.extend(["-map", "0"].iter().map(|s| s.to_string()));
        }
        a.extend(["-c", "copy", "-movflags", "+faststart"].iter().map(|s| s.to_string()));
        a.push(out.to_string_lossy().to_string());
        let o = run_proc(&ffmpeg(), &a, RunOpts { bg: true, job: Some(job), ..Default::default() }).await?;
        if o.code != 0 {
            if job.is_cancelled() {
                return Err(cancelled_err());
            }
            return Err(anyhow!("{}{}", tr!("Couldn't merge: "), o.stderr.lines().filter(|l| !l.is_empty()).last().unwrap_or("")));
        }
        Ok(out)
    }
    .await;
    let _ = std::fs::remove_dir_all(&tmp);
    r.map(Some)
}
fn none_str(s: &str) -> bool {
    s.is_empty() || s == "none"
}

/// o: { url, height, format, id, folder }
pub async fn yt_download(o: &Value, report: Reporter, job: &Job) -> Result<PathBuf> {
    let t = ensure_yt(Some(report.clone())).await?;
    let folder = PathBuf::from(o.s("folder"));
    std::fs::create_dir_all(&folder)?;
    let format = o.s("format");
    if !format.is_empty() && std::env::var("CLIPAI_NO_FAST").is_err() {
        match fast_download(&t, o, &report, job).await {
            Ok(Some(f)) => return Ok(f),
            Ok(None) => {}
            Err(e) => {
                if job.is_cancelled() || is_cancel(&e) {
                    return Err(cancelled_err());
                }
                report(&tr!("Fast download failed ({0}), switching to yt-dlp…", e), Some(0.0));
            }
        }
    }
    // fallback: yt-dlp downloads by itself
    let height = o.f("height") as i64;
    let fsel = if !format.is_empty() { format!("{format}/{}+ba/{}", format.split('+').next().unwrap(), selector(height)) } else { selector(height) };
    let started = now_ms();
    let mut args = base_args(&t);
    args.extend(
        [
            "--verbose", "-N", "4", "-f", &fsel, "--merge-output-format", "mp4", "-P", &folder.to_string_lossy(), "-o", "%(title).90B [%(id)s].%(ext)s",
            "--windows-filenames", "--no-mtime", "--newline", "--progress", "--progress-template",
            "download:CLIPAI %(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress._downloaded_bytes_str)s|%(progress._total_bytes_str)s|%(progress._total_bytes_estimate_str)s",
            "--print", "after_move:CLIPAI_FILE %(filepath)s",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    let ff = ffmpeg();
    if let Some(d) = ff.parent().filter(|d| !d.as_os_str().is_empty()) {
        args.push("--ffmpeg-location".into());
        args.push(d.to_string_lossy().to_string());
    }
    args.push(o.s("url"));
    let state = Arc::new(Mutex::new((0usize, -1f64, String::new()))); // part, lastPct, file
    let st2 = state.clone();
    let rp = report.clone();
    let on_line: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |line: &str| {
        static MINE: Lazy<Regex> = Lazy::new(|| Regex::new(r"CLIPAI\s+([\d.]+)%\|([^|]*)\|([^|]*)\|?([^|]*)\|?([^|]*)\|?(.*)").unwrap());
        static THEIRS: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[download\]\s+([\d.]+)% of\s+~?\s*(\S+)(?: at\s+(\S+))?(?: ETA\s+(\S+))?").unwrap());
        let m: Option<[String; 7]> = if let Some(c) = MINE.captures(line) {
            Some(std::array::from_fn(|i| c.get(i).map(|x| x.as_str().to_string()).unwrap_or_default()))
        } else {
            THEIRS.captures(line).map(|x| {
                let g = |i: usize| x.get(i).map(|v| v.as_str().to_string()).unwrap_or_default();
                [g(0), g(1), g(3), g(4), String::new(), g(2), String::new()]
            })
        };
        let mut s = st2.lock().unwrap();
        if let Some(m) = m {
            let pct: f64 = m[1].parse::<f64>().unwrap_or(0.0) / 100.0;
            if pct < s.1 - 0.5 {
                s.0 += 1;
            }
            s.1 = pct;
            let all = if s.0 == 0 { pct * 0.9 } else { 0.9 + pct.min(1.0) * 0.08 };
            let ok = |v: &str| {
                let v = v.trim();
                if v.is_empty() || Regex::new(r"(?i)NA|Unknown|N/A").unwrap().is_match(v) { String::new() } else { v.to_string() }
            };
            let size = if !ok(&m[5]).is_empty() { ok(&m[5]) } else { ok(&m[6]) };
            let text = format!(
                "{}: {}{}{}{}%{}{}",
                if s.0 == 0 { "Video".to_string() } else { tr!("Audio") },
                if !ok(&m[4]).is_empty() { format!("{}{}", ok(&m[4]), tr!(" of ")) } else { String::new() },
                size,
                if size.is_empty() { "" } else { " · " },
                m[1],
                if !ok(&m[2]).is_empty() { format!(" · {}", ok(&m[2])) } else { String::new() },
                if !ok(&m[3]).is_empty() { format!("{}{}", tr!(" · left "), ok(&m[3])) } else { String::new() }
            );
            rp(&text, Some(all.min(0.98)));
            return;
        }
        if let Some(stg) = stage(line) {
            let merging = stg == tr!("Merging video and audio…");
            rp(&stg, if merging { Some(0.99) } else { None });
        }
        if let Some(f) = line.trim().strip_prefix("CLIPAI_FILE ") {
            s.2 = f.trim().to_string();
        }
    });
    yt_run_live(&t.exe, &args, on_line, Some(job)).await?;
    let mut file = state.lock().unwrap().2.clone();
    if file.is_empty() || !Path::new(&file).exists() {
        if let Some(f) = find_by_id(&folder, &o.s("id"), started) {
            file = f.to_string_lossy().to_string();
        }
    }
    if file.is_empty() || !Path::new(&file).exists() {
        return Err(anyhow!("{}", tr!("The download finished but the file wasn't found in {0}.", folder.display())));
    }
    Ok(PathBuf::from(file))
}

/// fallback: find a newly created file containing [video id]
fn find_by_id(folder: &Path, id: &str, since: f64) -> Option<PathBuf> {
    let skip = Regex::new(r"(?i)\.(part|ytdl|temp)$").unwrap();
    let ok = Regex::new(r"(?i)\.(mp4|mkv|webm|mov|m4a)$").unwrap();
    let mut list: Vec<(PathBuf, f64)> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            if skip.is_match(&n) || !ok.is_match(&n) || (!id.is_empty() && !n.contains(&format!("[{id}]"))) {
                return None;
            }
            let t = e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as f64;
            (t >= since - 5000.0).then(|| (e.path(), t))
        })
        .collect();
    list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    list.into_iter().next().map(|x| x.0)
}

pub async fn yt_update() -> Result<String> {
    let dir = alat_dir();
    let yt = dir.join("yt-dlp.exe");
    if !yt.exists() {
        return Ok(tr!("yt-dlp isn't installed yet. It will be downloaded the first time you use it."));
    }
    let out = yt_run(&[yt.to_string_lossy().to_string()], &["-U".into()], quiet(), 120, None).await?;
    let _ = std::fs::write(dir.join("yt-dlp.json"), json!({ "updated": now_ms() }).to_string());
    Ok(out.lines().filter(|l| !l.is_empty()).last().map(|s| s.to_string()).unwrap_or_else(|| tr!("yt-dlp is up to date.")))
}
