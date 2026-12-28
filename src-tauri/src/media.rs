//! Reading, converting, and analyzing media with ffmpeg.
use crate::util::*;
use anyhow::{anyhow, Result};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::path::Path;
use tokio::sync::Mutex as AMutex;

fn explain(e: anyhow::Error) -> anyhow::Error {
    // ffmpeg.exe can vanish (antivirus / cleaner)
    if e.to_string().starts_with("ENOENT") {
        let dir = ffmpeg().parent().map(|p| p.display().to_string()).unwrap_or_default();
        anyhow!(tr!("The video engine (ffmpeg.exe) is missing from {0}. Close all ClipAI windows, use the folder (zip) version of ClipAI, and check your antivirus quarantine history.", dir))
    } else {
        e
    }
}

static TIME_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"time=(\d+):(\d+):([\d.]+)").unwrap());

/// run ffmpeg; returns its log (stderr). bg = background work, not stopped by Cancel
pub async fn run_ff(args: &[String], bg: bool, on_time: Option<&mut (dyn FnMut(f64) + Send)>) -> Result<String> {
    run_ff_in(args, bg, None, on_time).await
}
/// same as run_ff, run from a working folder (relative file names in filters)
pub async fn run_ff_in(args: &[String], bg: bool, cwd: Option<&Path>, mut on_time: Option<&mut (dyn FnMut(f64) + Send)>) -> Result<String> {
    let mut full = vec!["-hide_banner".to_string(), "-y".to_string()];
    full.extend_from_slice(args);
    let mut cb = |s: &str| {
        if let Some(f) = on_time.as_mut() {
            if let Some(m) = TIME_RE.captures_iter(s).last() {
                let t = m[1].parse::<f64>().unwrap_or(0.0) * 3600.0 + m[2].parse::<f64>().unwrap_or(0.0) * 60.0 + m[3].parse::<f64>().unwrap_or(0.0);
                f(t);
            }
        }
    };
    let out = run_proc(&ffmpeg(), &full, RunOpts { bg, cwd: cwd.map(|p| p.to_path_buf()), on_err: Some(&mut cb), ..Default::default() }).await.map_err(explain)?;
    if out.code == 0 {
        Ok(out.stderr)
    } else {
        let lines: Vec<&str> = out.stderr.trim().lines().collect();
        let last = lines[lines.len().saturating_sub(4)..].join(" | ");
        Err(anyhow!("{}{}", tr!("FFmpeg failed: "), last))
    }
}
pub async fn run(args: Vec<String>) -> Result<String> {
    run_ff(&args, false, None).await
}
pub async fn run_bg(args: Vec<String>) -> Result<String> {
    run_ff(&args, true, None).await
}

#[macro_export]
macro_rules! args {
    ($($a:expr),* $(,)?) => { vec![$(String::from($a)),*] };
}

pub async fn probe(file: &str) -> Result<Value> {
    if !Path::new(file).exists() {
        return Err(anyhow!("{}{}", tr!("File not found: "), file));
    }
    // "ffmpeg -i" without an output always exits 1; the info is on stderr
    let out = run_proc(&ffmpeg(), &args!["-hide_banner", "-i", file], RunOpts { bg: true, ..Default::default() }).await.map_err(explain)?;
    Ok(parse_probe(&out.stderr))
}

pub fn parse_probe(info: &str) -> Value {
    static D: Lazy<Regex> = Lazy::new(|| Regex::new(r"Duration: (\d+):(\d+):([\d.]+)").unwrap());
    static SIZE: Lazy<Regex> = Lazy::new(|| Regex::new(r"Stream #.*Video:.*?(\d{2,5})x(\d{2,5})").unwrap());
    static ROT: Lazy<Regex> = Lazy::new(|| Regex::new(r"rotation of (-?[\d.]+)").unwrap());
    static VCODEC: Lazy<Regex> = Lazy::new(|| Regex::new(r"Video: (\w+)").unwrap());
    static PIX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(yuv\w+|nv12|p010\w*)\b").unwrap());
    static INTER: Lazy<Regex> = Lazy::new(|| Regex::new(r"(top|bottom)( coded)? first").unwrap());
    let (mut w, mut h) = SIZE.captures(info).map(|c| (c[1].parse::<f64>().unwrap_or(0.0), c[2].parse::<f64>().unwrap_or(0.0))).unwrap_or((0.0, 0.0));
    if let Some(r) = ROT.captures(info) {
        if (r[1].parse::<f64>().unwrap_or(0.0).round() as i64).abs() % 180 == 90 {
            std::mem::swap(&mut w, &mut h);
        }
    }
    let hdr = if info.contains("arib-std-b67") { "hlg" } else if info.contains("smpte2084") { "pq" } else { "" };
    // video stream line, skipping cover-art pictures
    let vline = info.lines().find(|l| l.contains("Stream #") && l.contains("Video:") && !l.contains("attached pic")).unwrap_or("");
    let duration = D.captures(info).map(|c| c[1].parse::<f64>().unwrap_or(0.0) * 3600.0 + c[2].parse::<f64>().unwrap_or(0.0) * 60.0 + c[3].parse::<f64>().unwrap_or(0.0)).unwrap_or(0.0);
    json!({
        "width": w, "height": h, "hdr": hdr,
        "interlaced": INTER.is_match(vline),
        "vcodec": VCODEC.captures(vline).map(|c| c[1].to_string()).unwrap_or_default(),
        "pix": PIX.captures(vline).map(|c| c[1].to_string()).unwrap_or_default(),
        "duration": duration,
        "hasVideo": !vline.is_empty(),
        "hasAudio": info.lines().any(|l| l.contains("Stream #") && l.contains("Audio:")),
    })
}

// HDR video (HLG/PQ from phones) is converted to standard color so it doesn't look washed out
pub const TONEMAP: &str = "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p";
// AVCHD camera video (1080i) is usually interlaced: deinterlace so it doesn't show lines when moving
pub const DEINT: &str = "bwdif=mode=send_frame:deint=interlaced";
pub fn fix_vf(hdr: &str, interlaced: bool) -> String {
    let mut s = String::new();
    if interlaced {
        s.push_str(DEINT);
        s.push(',');
    }
    if !hdr.is_empty() {
        s.push_str(TONEMAP);
        s.push(',');
    }
    s
}

/// small proxy: fastest encode; decode on the graphics card when possible
pub async fn make_proxy(src: &str, out: &str, has_audio: bool, on_time: &mut (dyn FnMut(f64) + Send), hdr: &str, bg: bool, interlaced: bool) -> Result<()> {
    let mut a = args!["-i", src, "-map", "0:v:0"];
    if has_audio {
        a.extend(args!["-map", "0:a:0"]);
    }
    a.extend(args!["-vf", format!("{}fps=24,scale=480:480:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=fast_bilinear,format=yuv420p", fix_vf(hdr, interlaced)),
        "-c:v", "libx264", "-preset", "ultrafast", "-tune", "fastdecode", "-crf", "28", "-g", "12"]);
    if has_audio {
        a.extend(args!["-c:a", "aac", "-ac", "1", "-b:a", "64k"]);
    } else {
        a.push("-an".into());
    }
    a.extend(args!["-movflags", "+faststart", out]);
    let mut hw = args!["-hwaccel", "auto"];
    hw.extend(a.clone());
    match run_ff(&hw, bg, Some(on_time)).await {
        Ok(_) => Ok(()),
        Err(e) if is_cancel(&e) => Err(e),
        Err(_) => run_ff(&a, bg, Some(on_time)).await.map(|_| ()),
    }
}

/// photos become a 10-second still video for the preview & AI
pub async fn make_image_proxy(src: &str, out: &str) -> Result<()> {
    run(args!["-loop", "1", "-framerate", "12", "-t", "10", "-i", src, "-vf", "scale=480:480:force_original_aspect_ratio=decrease:force_divisible_by=2,format=yuv420p",
        "-c:v", "libx264", "-preset", "veryfast", "-g", "12", "-movflags", "+faststart", out]).await.map(|_| ())
}

pub async fn make_vo_proxy(src: &str, out: &str) -> Result<()> {
    run(args!["-i", src, "-vn", "-ac", "1", "-ar", "24000", "-b:a", "64k", out]).await.map(|_| ())
}

/// thumbnail strip for the timeline; only keyframes are decoded, so long videos take seconds
pub async fn filmstrip(src: &str, duration: f64, out: &str, bg: bool) -> Result<Value> {
    let step = (duration / 60.0).max(1.0);
    let count = ((duration / step).ceil() as i64).max(1);
    let vf = format!("fps=1/{}:round=up,scale=96:54:force_original_aspect_ratio=increase,crop=96:54,tile={}x1", num(step), count);
    let a = args!["-skip_frame", "nokey", "-i", src, "-vf", vf.clone(), "-frames:v", "1", "-q:v", "5", out];
    match run_ff(&a, bg, None).await {
        Ok(_) => {}
        Err(e) if is_cancel(&e) => return Err(e),
        Err(_) => {
            run_ff(&args!["-i", src, "-vf", vf, "-frames:v", "1", "-q:v", "5", out], bg, None).await?;
        }
    }
    Ok(json!({ "step": step, "count": count }))
}

/// waveform: 20 points per second, 0..100
pub async fn peaks(src: &str, tmp: &str, bg: bool) -> Result<Value> {
    run_ff(&args!["-i", src, "-vn", "-ac", "1", "-ar", "2000", "-f", "s8", tmp], bg, None).await?;
    let raw = std::fs::read(tmp)?;
    let _ = std::fs::remove_file(tmp);
    let out: Vec<i64> = raw.chunks(100).map(|c| {
        let m = c.iter().map(|&b| (b as i8 as i32).abs()).max().unwrap_or(0);
        (m as f64 / 1.27).round() as i64
    }).collect();
    Ok(json!(out))
}

/// frame samples for an AI that can only read images
pub async fn frames(src: &str, duration: f64) -> Result<Vec<Value>> {
    use base64::Engine;
    let count = ((duration / 3.0).ceil() as i64).clamp(2, 12);
    let mut out = vec![];
    let dir = make_temp("clipai-frames-")?;
    for i in 0..count {
        let t = fix(duration * (i as f64 + 0.5) / count as f64, 1);
        let file = dir.join(format!("frame-{i}.jpg"));
        run(args!["-ss", num(t), "-i", src, "-frames:v", "1", "-vf", "scale=384:384:force_original_aspect_ratio=decrease", "-q:v", "6", file.to_string_lossy()]).await?;
        if let Ok(b) = std::fs::read(&file) {
            out.push(json!({ "t": t, "b64": base64::engine::general_purpose::STANDARD.encode(b) }));
        }
    }
    let _ = std::fs::remove_dir_all(dir);
    Ok(out)
}

/// test image with 3 color bands in random order; returns (base64 jpeg, expected names)
pub async fn color_test() -> Result<(String, Vec<Vec<String>>)> {
    use base64::Engine;
    let all = [("red", ["merah", "red"]), ("lime", ["hijau", "green"]), ("blue", ["biru", "blue"]), ("yellow", ["kuning", "yellow"]), ("black", ["hitam", "black"])];
    let mut idx: Vec<usize> = (0..all.len()).collect();
    let seed = now_ms() as u64;
    // simple shuffle without an RNG crate
    for i in (1..idx.len()).rev() {
        let j = ((seed.wrapping_mul(6364136223846793005).wrapping_add(i as u64 * 1442695040888963407)) >> 33) as usize % (i + 1);
        idx.swap(i, j);
    }
    let pick: Vec<_> = idx[..3].iter().map(|&i| all[i]).collect();
    let dir = make_temp("clipai-color-")?;
    let file = dir.join("color.jpg");
    let mut a = vec![];
    for (c, _) in &pick {
        a.extend(args!["-f", "lavfi", "-i", format!("color={c}:s=100x200:d=1")]);
    }
    a.extend(args!["-filter_complex", "hstack=inputs=3", "-frames:v", "1", file.to_string_lossy()]);
    run(a).await?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(std::fs::read(&file)?);
    let _ = std::fs::remove_dir_all(dir);
    Ok((b64, pick.iter().map(|(_, n)| n.iter().map(|s| s.to_string()).collect()).collect()))
}

/// silent stretches [start, end] (end = f64::INFINITY when silence runs to the end)
pub async fn silences(src: &str, noise: f64, min_dur: f64) -> Result<Vec<(f64, f64)>> {
    static RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"silence_(start|end): (-?[\d.]+)").unwrap());
    let log = run(args!["-i", src, "-vn", "-af", format!("silencedetect=noise={}dB:d={}", num(noise), num(min_dur)), "-f", "null", "-"]).await?;
    let mut out = vec![];
    let mut start: Option<f64> = None;
    for m in RE.captures_iter(&log) {
        let v: f64 = m[2].parse().unwrap_or(0.0);
        if &m[1] == "start" {
            start = Some(v.max(0.0));
        } else if let Some(s) = start.take() {
            out.push((s, v));
        }
    }
    if let Some(s) = start {
        out.push((s, f64::INFINITY));
    }
    Ok(out)
}

/// sharper preview: 720p or 1080p, with dense keyframes so seeking is fast
pub async fn make_view(src: &str, out: &str, side: i64, crf: i64, has_audio: bool, hdr: &str, interlaced: bool, on_time: &mut (dyn FnMut(f64) + Send)) -> Result<()> {
    let mut a = args!["-i", src, "-map", "0:v:0"];
    if has_audio {
        a.extend(args!["-map", "0:a:0"]);
    }
    a.extend(args!["-vf", format!("{}scale={side}:{side}:force_original_aspect_ratio=decrease:force_divisible_by=2,fps=fps='min(source_fps,30)',format=yuv420p", fix_vf(hdr, interlaced)),
        "-c:v", "libx264", "-preset", "veryfast", "-crf", crf.to_string(), "-g", "15"]);
    if has_audio {
        a.extend(args!["-c:a", "aac", "-b:a", "128k"]);
    } else {
        a.push("-an".into());
    }
    a.extend(args!["-movflags", "+faststart", out]);
    run_ff(&a, false, Some(on_time)).await.map(|_| ())
}

/// camera changes in the source video (hard cuts between angles)
pub async fn scenes(src: &str, from: f64, to: f64, threshold: f64) -> Result<Vec<f64>> {
    static RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"pts_time:\s*([\d.]+)").unwrap());
    let log = run(args!["-ss", num(from), "-t", num((to - from).max(0.1)), "-i", src, "-an", "-vf", format!("select='gt(scene,{})',showinfo", num(threshold)), "-f", "null", "-"]).await?;
    let mut out: Vec<f64> = vec![];
    for m in RE.captures_iter(&log) {
        let t = fix(m[1].parse::<f64>().unwrap_or(0.0) + from, 2);
        if t > from + 0.3 && t < to - 0.3 && out.last().map_or(true, |l| t - l > 0.6) {
            out.push(t);
        }
    }
    Ok(out)
}

/// graphics card encoders that actually work on this computer (checked once)
static GPU: Lazy<AMutex<Option<Vec<String>>>> = Lazy::new(|| AMutex::new(None));
pub async fn gpu_encoders() -> Result<Vec<String>> {
    let mut g = GPU.lock().await;
    if let Some(v) = g.as_ref() {
        return Ok(v.clone());
    }
    let mut found = vec![];
    for name in ["h264_nvenc", "h264_qsv", "h264_amf"] {
        match run(args!["-f", "lavfi", "-i", "color=black:s=640x360:d=0.3", "-pix_fmt", "yuv420p", "-c:v", name, "-f", "null", "-"]).await {
            Ok(_) => found.push(name.to_string()),
            Err(e) if is_cancel(&e) => return Err(e),
            Err(_) => {}
        }
    }
    *g = Some(found.clone());
    Ok(found)
}

/// raw grayscale frames of a time range (for face tracking and motion scoring)
pub async fn gray_frames(src: &str, from: f64, to: f64, fps: f64, w: u32, h: u32, extra_vf: &str) -> Result<Vec<Vec<u8>>> {
    let vf = format!("{extra_vf}fps={},scale={w}:{h}:flags=area,format=gray", num(fps));
    let a = args!["-hide_banner", "-ss", num(from), "-t", num((to - from).max(0.05)), "-i", src, "-an", "-vf", vf, "-f", "rawvideo", "-pix_fmt", "gray", "-"];
    let out = run_proc(&ffmpeg(), &a, RunOpts { keep_stdout: true, ..Default::default() }).await.map_err(explain)?;
    if out.code != 0 && out.stdout.is_empty() {
        let lines: Vec<&str> = out.stderr.trim().lines().collect();
        return Err(anyhow!("{}{}", tr!("FFmpeg failed: "), lines[lines.len().saturating_sub(3)..].join(" | ")));
    }
    let size = (w * h) as usize;
    Ok(out.stdout.chunks_exact(size).map(|c| c.to_vec()).collect())
}

/// mono PCM samples (s16 → f32) of a file or time range
pub async fn pcm(src: &str, from: Option<f64>, to: Option<f64>, rate: u32) -> Result<Vec<f32>> {
    let mut a = args!["-hide_banner"];
    if let Some(f) = from {
        a.extend(args!["-ss", num(f)]);
    }
    if let (Some(f), Some(t)) = (from, to) {
        a.extend(args!["-t", num((t - f).max(0.05))]);
    }
    a.extend(args!["-i", src, "-vn", "-ac", "1", "-ar", rate.to_string(), "-f", "s16le", "-"]);
    let out = run_proc(&ffmpeg(), &a, RunOpts { keep_stdout: true, ..Default::default() }).await.map_err(explain)?;
    Ok(out.stdout.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect())
}
