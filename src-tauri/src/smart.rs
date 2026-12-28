//! Motion scoring & music beat, computed on this computer (no AI)
use crate::plan::{cut_len, round2, speed};
use crate::util::*;
use crate::{args, media};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::path::Path;

const N: usize = 96;
pub const FPS: f64 = 12.0;
const RANGE: i64 = 12;

/// best shift between two profiles (row / column averages)
fn shift(a: &[f32], b: &[f32]) -> i64 {
    let (mut best, mut best_err) = (0i64, f32::INFINITY);
    for d in -RANGE..=RANGE {
        let mut e = 0f32;
        for i in RANGE as usize..N - RANGE as usize {
            e += (a[i] - b[(i as i64 + d) as usize]).abs();
        }
        e += d.abs() as f32 * 4.0; // if it's the same, treat it as still
        if e < best_err {
            best_err = e;
            best = d;
        }
    }
    best
}

pub type Frame = [f64; 5]; // dx, dy, diff, edge, light

pub fn motion_frames(v: &Value) -> Vec<Frame> {
    v.as_array().cloned().unwrap_or_default().iter().map(|f| {
        let a = f.as_array().cloned().unwrap_or_default();
        std::array::from_fn(|i| a.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0))
    }).collect()
}

pub async fn analyze_motion(file: &str) -> Result<Value> {
    let a = args!["-v", "error", "-i", file, "-an", "-vf", format!("fps={},scale={N}:{N},format=gray", num(FPS)), "-f", "rawvideo", "-"];
    let out = run_proc(&ffmpeg(), &a, RunOpts { keep_stdout: true, ..Default::default() }).await?;
    if out.code != 0 {
        return Err(anyhow!("{}", tr!("Couldn't analyze the file (or it was cancelled).")));
    }
    let data = out.stdout;
    let res = tokio::task::spawn_blocking(move || {
        let size = N * N;
        let mut frames: Vec<Value> = vec![];
        let mut prev: Option<(&[u8], Vec<f32>, Vec<f32>)> = None;
        for f in data.chunks_exact(size) {
            let mut col = vec![0f32; N];
            let mut row = vec![0f32; N];
            let (mut sum, mut edge) = (0f64, 0f64);
            for y in 0..N {
                for x in 0..N {
                    let i = y * N + x;
                    let v = f[i] as f32;
                    sum += v as f64;
                    col[x] += v / N as f32;
                    row[y] += v / N as f32;
                    if x > 0 && y > 0 && x < N - 1 && y < N - 1 {
                        edge += (4.0 * v - f[i - 1] as f32 - f[i + 1] as f32 - f[i - N] as f32 - f[i + N] as f32).abs() as f64;
                    }
                }
            }
            let (mut dx, mut dy, mut diff) = (0i64, 0i64, 0f64);
            if let Some((pf, pc, pr)) = &prev {
                dx = shift(pc, &col);
                dy = shift(pr, &row);
                let mut n = 0f64;
                let mut y = RANGE as usize;
                while y < N - RANGE as usize {
                    let mut x = RANGE as usize;
                    while x < N - RANGE as usize {
                        let j = ((y as i64 + dy) * N as i64 + x as i64 + dx) as usize;
                        diff += (f[j] as f64 - pf[y * N + x] as f64).abs();
                        n += 1.0;
                        x += 2;
                    }
                    y += 2;
                }
                diff /= n;
            }
            frames.push(json!([dx, dy, fix(diff, 1), fix(edge / size as f64, 2), (sum / size as f64).round()]));
            prev = Some((f, col, row));
        }
        Value::Array(frames)
    })
    .await?;
    Ok(res)
}

/// 0-100 score for the range [start, start+len]
pub fn score_window(frames: &[Frame], start: f64, len: f64) -> f64 {
    let a = ((start * FPS).round() as i64).max(1) as usize;
    let b = ((start + len) * FPS).round().min(frames.len() as f64) as usize;
    if b < a + 3 {
        return 0.0;
    }
    let mut edges: Vec<f64> = frames.iter().map(|f| f[3]).collect();
    edges.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let sharp_ref = edges.get((frames.len() as f64 * 0.8) as usize).copied().filter(|v| *v != 0.0).unwrap_or(1.0);
    let (mut jerk, mut spd, mut sharp, mut light, mut diff, mut jumps) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for i in a..b {
        let [dx, dy, d, e, y] = frames[i];
        jerk += (dx - frames[i - 1][0]).hypot(dy - frames[i - 1][1]);
        spd += dx.hypot(dy);
        sharp += e;
        light += y;
        diff += d;
        if d > 38.0 {
            jumps += 1.0;
        }
    }
    let n = (b - a) as f64;
    jerk /= n;
    spd /= n;
    sharp /= n;
    light /= n;
    diff /= n;
    let mut score = 100.0;
    score -= (jerk * 16.0).min(45.0); // shaky / choppy
    score -= ((1.0 - sharp / sharp_ref).max(0.0) * 55.0).min(30.0); // blurry
    score -= if light < 55.0 { (55.0 - light) * 0.7 } else if light > 205.0 { (light - 205.0) * 0.8 } else { 0.0 };
    score -= (spd - 5.0).max(0.0) * 5.0; // too fast
    if spd < 0.25 && diff < 2.5 {
        score -= 15.0; // completely still
    }
    score -= jumps * 8.0; // jump / covered
    score.round().clamp(0.0, 100.0)
}

#[derive(Clone, Copy, Debug)]
pub struct Win {
    pub start: f64,
    pub end: f64,
    pub score: f64,
}

/// best window (optionally limited to a range and avoiding parts already used)
pub fn best_window(frames: &[Frame], duration: f64, len: f64, from: f64, to: f64, avoid: &[(f64, f64)]) -> Option<Win> {
    let mut best: Option<Win> = None;
    let lo = from.max(0.0);
    let hi = duration.min(to) - len;
    let mut s = lo;
    while s <= hi + 1e-6 {
        if !avoid.iter().any(|&(x, y)| s < y && s + len > x) {
            let score = score_window(frames, s, len);
            if best.map_or(true, |b| score > b.score) {
                best = Some(Win { start: round2(s), end: round2(s + len), score });
            }
        }
        s += 0.25;
    }
    best
}

/// build a montage: best moments spread across all footage, in list order
pub fn montage(clips: &[Value], motion: &serde_json::Map<String, Value>, target: f64, len: f64) -> Vec<Value> {
    let count = ((target / len).round() as usize).max(1);
    let frames: Vec<Vec<Frame>> = clips.iter().map(|c| motion.get(&c.s("id")).map(motion_frames).unwrap_or_default()).collect();
    let mut picked: Vec<Vec<Win>> = vec![vec![]; clips.len()];
    for _ in 0..count {
        let mut options: Vec<(usize, Win)> = clips.iter().enumerate().filter_map(|(k, c)| {
            if c.b("image") {
                return if picked[k].is_empty() { Some((k, Win { start: 0.0, end: len.min(c.f("duration")), score: 60.0 })) } else { None };
            }
            let l = len.min(c.f("duration"));
            let avoid: Vec<(f64, f64)> = picked[k].iter().map(|p| (p.start - 0.5, p.end + 0.5)).collect();
            best_window(&frames[k], c.f("duration"), l, 0.0, c.f("duration"), &avoid).map(|w| (k, w))
        }).collect();
        if options.is_empty() {
            break;
        }
        // the least used footage goes first for variety
        options.sort_by(|a, b| picked[a.0].len().cmp(&picked[b.0].len()).then(b.1.score.partial_cmp(&a.1.score).unwrap()));
        let (k, w) = options[0];
        picked[k].push(w);
    }
    let moves = ["zoomin", "", "zoomout", ""];
    let trans = ["none", "none", "slideleft", "none", "dissolve", "none", "slideup"];
    let mut out = vec![];
    for (k, c) in clips.iter().enumerate() {
        let mut list = picked[k].clone();
        list.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
        for p in list {
            let i = out.len();
            out.push(json!({ "clipId": c["id"], "start": p.start, "end": p.end, "note": tr!("score {0}", p.score), "motion": moves[i % 4], "transition": if i > 0 { trans[i % 7] } else { "none" } }));
        }
    }
    out
}

/// shift each cut to a smoother moment around the AI's pick
pub fn refine(cuts: Vec<Value>, clips: &[Value], motion: &serde_json::Map<String, Value>, skip: impl Fn(&Value) -> bool) -> Vec<Value> {
    cuts.into_iter().map(|mut c| {
        let Some(clip) = clips.iter().find(|k| k.s("id") == c.s("clipId")) else { return c };
        if clip.b("image") || skip(&c) {
            return c;
        }
        let fr = motion.get(&c.s("clipId")).map(motion_frames).unwrap_or_default();
        let len = c.f("end") - c.f("start");
        let old = score_window(&fr, c.f("start"), len);
        if let Some(w) = best_window(&fr, clip.f("duration"), len, c.f("start") - 3.0, c.f("end") + 3.0, &[]) {
            if w.score >= old + 6.0 {
                c["start"] = json!(w.start);
                c["end"] = json!(w.end);
            }
        }
        c
    }).collect()
}

fn envelope(pcm: &[f32], rate: usize, gain: f64) -> Vec<f64> {
    let hop = (rate as f64 / 100.0).round() as usize;
    let mut env = vec![];
    let mut last = 0f64;
    let mut i = 0;
    while i + hop <= pcm.len() {
        let e: f64 = pcm[i..i + hop].iter().map(|v| (*v as f64) * (*v as f64)).sum();
        let v = (1.0 + e / hop as f64 * gain).ln();
        env.push((v - last).max(0.0));
        last = v;
        i += hop;
    }
    env
}

/// beat: energy spikes -> tempo estimate -> list of beat times
pub fn beats_from_samples(pcm: &[f32], rate: usize) -> Vec<f64> {
    let env = envelope(pcm, rate, 1.0);
    if env.len() < 300 {
        return vec![];
    }
    let (mut period, mut best) = (0usize, 0f64);
    for lag in 33..=86 {
        // 70-180 BPM
        let mut s = 0.0;
        for i in lag..env.len() {
            s += env[i] * env[i - lag];
        }
        s /= (env.len() - lag) as f64;
        if s > best {
            best = s;
            period = lag;
        }
    }
    if period == 0 {
        return vec![];
    }
    // refine period & phase by sweeping fractional values
    let (mut fs, mut fp, mut fph) = (-1f64, 0f64, 0f64);
    let mut p = period as f64 - 0.5;
    while p <= period as f64 + 0.5 {
        let mut ph = 0.0;
        while ph < p {
            let mut s = 0.0;
            let mut t = ph;
            while t < (env.len() - 1) as f64 {
                s += env[t.round() as usize];
                t += p;
            }
            if s > fs {
                fs = s;
                fp = p;
                fph = ph;
            }
            ph += 1.0;
        }
        p += 0.05;
    }
    let mut out = vec![];
    let mut t = fph;
    while t < env.len() as f64 {
        out.push(round2(t / 100.0));
        t += fp;
    }
    out
}

/// chill / medium / fast music: tempo + how dense the hits are
pub fn mood_from_samples(pcm: &[f32], rate: usize) -> Value {
    let list = beats_from_samples(pcm, rate);
    let mut gaps: Vec<f64> = list.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let bpm = if gaps.is_empty() { 0.0 } else { (60.0 / gaps[gaps.len() >> 1]).round() };
    let env = envelope(pcm, rate, 1000.0);
    let n = env.len().max(1) as f64;
    let mean = env.iter().sum::<f64>() / n;
    let sd = (env.iter().map(|b| (b - mean).powi(2)).sum::<f64>() / n).sqrt();
    let (mut hits, mut last_hit) = (0, -99i64);
    for (i, v) in env.iter().enumerate() {
        if *v > mean + 2.0 * sd && i as i64 - last_hit > 8 {
            hits += 1;
            last_hit = i as i64;
        }
    }
    let density = fix(hits as f64 / (env.len() as f64 / 100.0).max(1.0), 2);
    let mood = if bpm >= 118.0 || density > 3.2 { "cepat" } else if bpm > 0.0 && bpm < 95.0 && density < 2.0 { "santai" } else { "sedang" };
    json!({ "bpm": bpm, "density": density, "mood": mood })
}

async fn samples(file: &str, secs: f64) -> Result<Vec<f32>> {
    media::pcm(file, Some(0.0), Some(secs), 8000).await
}
pub async fn mood(file: &str) -> Result<Value> {
    let p = samples(file, 180.0).await?;
    Ok(tokio::task::spawn_blocking(move || mood_from_samples(&p, 8000)).await?)
}
pub async fn beats(file: &str) -> Result<Value> {
    let p = samples(file, 600.0).await?;
    Ok(json!(tokio::task::spawn_blocking(move || beats_from_samples(&p, 8000)).await?))
}

/// each cut is moved to the nearest beat (the song loops if it runs out)
pub fn snap_to_beats(cuts: Vec<Value>, list: &[f64], clips: &[Value], music_len: f64) -> Vec<Value> {
    if list.len() < 4 {
        return cuts;
    }
    let mut all = vec![];
    let mut k = 0;
    while k < 40 && (k as f64) * music_len < 3600.0 {
        for b in list {
            all.push(k as f64 * music_len + b);
        }
        k += 1;
    }
    let (mut at, mut want) = (0.0, 0.0);
    cuts.into_iter().map(|c| {
        let dur = clips.iter().find(|k| k.s("id") == c.s("clipId")).map(|k| k.f("duration")).unwrap_or(c.f("end"));
        let sp = speed(&c);
        want += cut_len(&c);
        let max = at + (dur - c.f("start")) / sp;
        let b = all.iter().copied().filter(|b| *b >= at + 0.6 && *b <= max + 1e-3).min_by(|x, y| (x - want).abs().partial_cmp(&(y - want).abs()).unwrap());
        let mut next = c.clone();
        if let Some(b) = b {
            if (b - want).abs() <= 2.5 {
                next["end"] = json!(round2(c.f("start") + (b - at) * sp));
            }
        }
        at += cut_len(&next);
        next
    }).collect()
}

#[allow(dead_code)]
fn _p(_: &Path) {}
