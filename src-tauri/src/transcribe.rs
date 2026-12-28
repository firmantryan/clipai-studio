//! Speech -> per-word text, on this computer (whisper.cpp). No internet needed once the model is downloaded.
use crate::app::Reporter;
use crate::util::*;
use crate::{args, media};
use anyhow::{anyhow, Result};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub fn model_info(key: &str) -> (&'static str, &'static str) {
    match key {
        "cepat" => ("ggml-base-q5_1.bin", "Fast"),
        "akurat" => ("ggml-large-v3-turbo-q5_0.bin", "Accurate"),
        _ => ("ggml-small-q5_1.bin", "Balanced"),
    }
}

/// for testing on Linux: CLIPAI_WHISPER='["python3","/path/fake.py"]'
fn override_exe() -> Option<Vec<String>> {
    std::env::var("CLIPAI_WHISPER").ok().and_then(|s| serde_json::from_str(&s).ok())
}

pub async fn ensure_model(dir: &Path, key: &str, report: Reporter) -> Result<PathBuf> {
    let (file, label) = model_info(key);
    let path = dir.join(file);
    if override_exe().is_some() || path.exists() {
        return Ok(path);
    }
    let url = format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{file}");
    let lbl = tr!(label);
    let r2 = report.clone();
    let rep: Reporter = Arc::new(move |_t: &str, p: Option<f64>| {
        // the generic download text is replaced by the speech-model text
        r2(&tr!("Downloading speech model {0} (one time only)… {1}%", lbl, (p.unwrap_or(0.0) * 100.0).round()), p);
    });
    crate::alat::download(&url, &path, &tr!(label), Some(rep)).await.map_err(|e| {
        if is_cancel(&e) { e } else { anyhow!("{} {e}", tr!("Couldn't download the speech model ({0}). Check your internet connection and try again.", "")) }
    })
}

fn to_sec(t: &str) -> f64 {
    let p: Vec<f64> = t.replace(',', ".").split(':').map(|x| x.parse().unwrap_or(0.0)).collect();
    if p.len() == 3 { p[0] * 3600.0 + p[1] * 60.0 + p[2] } else { p.iter().fold(0.0, |a, x| a * 60.0 + x) }
}

/// whisper.cpp -oj -ml 1 -sow: one segment = one word
pub fn parse(j: &Value, offset: f64) -> Vec<Value> {
    static TAG: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[\[(*].*[\])*]$").unwrap());
    static LAUGH: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)tertawa|ketawa|tawa|laugh|haha|risa|rire|lacht|risos|smiech|笑").unwrap());
    let mut words: Vec<Value> = vec![];
    for r in j.arr("transcription") {
        let raw = r.s("text");
        let text = raw.trim().to_string();
        if text.is_empty() {
            continue;
        }
        if TAG.is_match(&text) {
            // [Music], (applause), (laughs)
            if LAUGH.is_match(&text) {
                if let Some(last) = words.last_mut() {
                    let n = last.f("laugh") + 1.0;
                    last["laugh"] = json!(n);
                }
            }
            continue;
        }
        let (s, e) = if r.get("offsets").is_some() {
            (r["offsets"].f("from") / 1000.0, r["offsets"].f("to") / 1000.0)
        } else {
            (to_sec(&r["timestamps"].s("from")), to_sec(&r["timestamps"].s("to")))
        };
        // word pieces without a leading space are joined to the previous word
        if !words.is_empty() && !raw.starts_with(char::is_whitespace) {
            let last = words.last_mut().unwrap();
            let w = format!("{}{}", last.s("w"), text);
            last["w"] = json!(w);
            last["e"] = json!(e + offset);
            continue;
        }
        words.push(json!({ "w": text, "s": fix(s + offset, 2), "e": fix(e + offset, 2) }));
    }
    words
}

/// rough physical core count: modern processors have 2 threads per core
pub fn physical_cores() -> usize {
    let n = num_cpus::get();
    if n >= 4 { (n + 1) / 2 } else { n }
}

/// one whisper process for one audio piece
async fn run_whisper(exe: &[String], a: &[String], on_pct: &mut (dyn FnMut(f64) + Send)) -> Result<()> {
    static PCT: Lazy<Regex> = Lazy::new(|| Regex::new(r"progress\s*=\s*(\d+)%").unwrap());
    let mut all: Vec<String> = exe[1..].to_vec();
    all.extend_from_slice(a);
    let mut on = |s: &str| {
        if let Some(c) = PCT.captures_iter(s).last() {
            on_pct(c[1].parse::<f64>().unwrap_or(0.0) / 100.0);
        }
    };
    let o = run_proc(Path::new(&exe[0]), &all, RunOpts { on_err: Some(&mut on), ..Default::default() })
        .await
        .map_err(|e| if is_cancel(&e) { e } else { anyhow!("{}{e}", tr!("The transcription engine failed to run: ")) })?;
    if o.code == 0 {
        return Ok(());
    }
    // 0xC0000135: the Microsoft Visual C++ DLLs are not installed
    if o.code == -1073741515 || o.code as u32 == 3221225781 {
        return Err(anyhow!("{}", tr!("This Windows doesn't have the \"Microsoft Visual C++ Redistributable (x64)\" yet. Install it from Microsoft's website (vc_redist.x64.exe), then try again.")));
    }
    let last: Vec<&str> = o.stderr.lines().filter(|l| !l.is_empty()).collect();
    Err(anyhow!("{}", tr!("Transcription failed (code {0}). {1}", o.code, last[last.len().saturating_sub(2)..].join(" "))))
}

/// cut points at the nearest pause in speech, so no word is split
async fn split_points(wav: &str, dur: f64, parts: usize) -> Result<Vec<f64>> {
    let log = media::run(args!["-i", wav, "-af", "silencedetect=noise=-32dB:d=0.3", "-f", "null", "-"]).await?;
    let (ra, rb) = (Regex::new(r"silence_start:\s*([\d.]+)").unwrap(), Regex::new(r"silence_end:\s*([\d.]+)").unwrap());
    let mut quiet = vec![];
    let mut start: Option<f64> = None;
    for line in log.lines() {
        if let Some(c) = ra.captures(line) {
            start = c[1].parse().ok();
        }
        if let (Some(c), Some(s)) = (rb.captures(line), start) {
            quiet.push((s + c[1].parse::<f64>().unwrap_or(s)) / 2.0);
            start = None;
        }
    }
    let mut out = vec![0.0];
    for k in 1..parts {
        let target = dur * k as f64 / parts as f64;
        let near = quiet.iter().copied().filter(|t| (t - target).abs() < 40.0).min_by(|x, y| (x - target).abs().partial_cmp(&(y - target).abs()).unwrap());
        out.push(fix(near.unwrap_or(target), 2));
    }
    out.push(dur);
    Ok(out)
}

fn fmt_left(s: f64) -> String {
    if s >= 90.0 { tr!("~{0} min left", (s / 60.0).round()) } else { tr!("~{0} sec left", (s / 5.0).round().max(1.0) * 5.0) }
}

pub struct Words {
    pub words: Vec<Value>,
    pub engine: String,
    pub seconds: f64,
}

pub async fn transcribe(file: &str, model: &str, lang: &str, model_dir: &Path, bin_dir: &Path, gpu_dir: &Path, tmp: &Path, report: Reporter) -> Result<Words> {
    let model_file = ensure_model(model_dir, model, report.clone()).await?;
    let wav = tmp.join("suara.wav").to_string_lossy().to_string();
    let base = tmp.join("teks").to_string_lossy().to_string();
    report(&tr!("Preparing audio…"), Some(0.0));
    media::run(args!["-i", file, "-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le", &wav]).await?;
    let dur = media::probe(&wav).await?.f("duration");
    let ov = override_exe();
    let cpu_exe = ov.clone().unwrap_or_else(|| vec![bin_dir.join(exe_name("whisper-cli")).to_string_lossy().to_string()]);
    if ov.is_none() && !Path::new(&cpu_exe[0]).exists() {
        return Err(anyhow!("{}", tr!("The transcription engine (whisper-cli.exe) is missing. Use the complete folder (zip) version of ClipAI.")));
    }
    let gpu_exe = gpu_dir.join("whisper-cli.exe");
    let gpu_exe = (ov.is_none() && gpu_exe.exists()).then(|| vec![gpu_exe.to_string_lossy().to_string()]);
    // one candidate per word (not 5): 3-5x faster, nearly the same result
    let lang = if lang.is_empty() { "auto" } else { lang };
    let common = args!["-m", model_file.to_string_lossy(), "-l", lang, "-oj", "-ml", "1", "-sow", "-pp", "-bs", "1", "-bo", "1"];
    let started = now_ms();
    let rep = report.clone();
    let progress = move |p: f64, how: &str| {
        let el = (now_ms() - started) / 1000.0;
        let left = if p > 0.03 { el / p * (1.0 - p) } else { 0.0 };
        rep(&tr!("Listening to speech{0}… {1}%{2}", how, (p * 100.0).round(), if left > 0.0 { format!(" ({})", fmt_left(left)) } else { String::new() }), Some(p));
    };
    let mut words: Option<Vec<Value>> = None;
    let mut used = "CPU";
    if let Some(g) = gpu_exe {
        let mut a = common.clone();
        a.extend(args!["-fa", "-t", "4", "-f", &wav, "-of", &base]);
        let how = tr!(" with graphics card");
        let pr = progress.clone();
        match run_whisper(&g, &a, &mut |p| pr(p, &how)).await {
            Ok(_) => {
                let j: Value = serde_json::from_str(&std::fs::read_to_string(format!("{base}.json"))?)?;
                words = Some(parse(&j, 0.0));
                used = "GPU";
            }
            Err(e) => {
                if is_cancel(&e) {
                    return Err(e);
                }
                report(&tr!("Graphics card failed, switching to the processor…"), Some(0.0));
            }
        }
    }
    if words.is_none() {
        // long videos on many-core processors: split into several parts transcribed at the same time
        let cores = physical_cores();
        let parts = std::env::var("CLIPAI_STT_PARTS").ok().and_then(|v| v.parse().ok()).unwrap_or(if dur > 480.0 { (cores / 4).clamp(1, 4) } else { 1 });
        let threads = (cores / parts).clamp(2, 8);
        let edges = if parts > 1 { split_points(&wav, dur, parts).await? } else { vec![0.0, dur] };
        let pct = Arc::new(Mutex::new(vec![0f64; parts]));
        let how = if parts > 1 { tr!(" ({0} parts at once)", parts) } else { String::new() };
        let jobs = (0..parts).map(|k| {
            let (from, to) = (edges[k], edges[k + 1]);
            let piece = if parts > 1 { tmp.join(format!("suara{k}.wav")).to_string_lossy().to_string() } else { wav.clone() };
            let out = if parts > 1 { format!("{base}{k}") } else { base.clone() };
            let (cpu_exe, common, pct, how, progress, wav) = (cpu_exe.clone(), common.clone(), pct.clone(), how.clone(), progress.clone(), wav.clone());
            async move {
                if parts > 1 {
                    media::run(args!["-ss", num(from), "-to", num(to), "-i", &wav, "-c", "copy", &piece]).await?;
                }
                let mut a = common;
                a.extend(args!["-t", threads.to_string(), "-f", &piece, "-of", &out]);
                run_whisper(&cpu_exe, &a, &mut |p| {
                    let avg = {
                        let mut g = pct.lock().unwrap();
                        g[k] = p;
                        g.iter().sum::<f64>() / parts as f64
                    };
                    progress(avg, &how);
                })
                .await?;
                let j: Value = serde_json::from_str(&std::fs::read_to_string(format!("{out}.json"))?)?;
                if parts > 1 {
                    let _ = std::fs::remove_file(&piece);
                }
                Ok::<_, anyhow::Error>(parse(&j, if parts > 1 { from } else { 0.0 }))
            }
        });
        let res = futures_util::future::try_join_all(jobs).await;
        match res {
            Ok(r) => words = Some(r.into_iter().flatten().collect()),
            // the other parts stop by themselves (their processes end when dropped)
            Err(e) => return Err(e),
        }
    }
    let _ = std::fs::remove_file(&wav);
    let words = words.unwrap();
    if words.is_empty() {
        return Err(anyhow!("{}", tr!("No speech could be heard in this video.")));
    }
    Ok(Words { words, engine: used.into(), seconds: ((now_ms() - started) / 1000.0).round() })
}
