//! Pure logic: turns AI output into a list of cuts that is guaranteed to be valid.
//! Cuts, subtitles, and clips are kept as JSON objects so fields the window adds are preserved.
use crate::util::V;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub fn round2(n: f64) -> f64 {
    (n * 100.0).round() / 100.0
}
pub fn speed(c: &Value) -> f64 {
    let s = c.f("speed");
    if s > 0.0 { s } else { 1.0 }
}
/// cut length on the timeline (after speed)
pub fn cut_len(c: &Value) -> f64 {
    (c.f("end") - c.f("start")) / speed(c)
}

/// "1:15.5" or 75.5 -> seconds (NaN when unreadable)
pub fn to_sec(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => {
            let s = s.trim();
            if s.is_empty() {
                return f64::NAN;
            }
            s.split(':').fold(0.0, |a, p| a * 60.0 + p.trim().parse::<f64>().unwrap_or(f64::NAN))
        }
        _ => f64::NAN,
    }
}

fn clip_by_id<'a>(clips: &'a [Value], id: &str) -> Option<&'a Value> {
    clips.iter().find(|c| c.s("id") == id)
}

/// per-cut settings are kept when the AI revises
const EXTRAS: [&str; 9] = ["speed", "volume", "filter", "transition", "motion", "light", "scale", "x", "y"];
pub fn carry_extras(cuts: Vec<Value>, current: &[Value]) -> Vec<Value> {
    cuts.into_iter().map(|mut c| {
        let old = current.iter().find(|o| o.s("clipId") == c.s("clipId") && o.f("end").min(c.f("end")) - o.f("start").max(c.f("start")) > 0.2);
        if let Some(o) = old {
            for k in EXTRAS {
                if let Some(v) = o.get(k) {
                    if !v.is_null() { c[k] = v.clone(); }
                }
            }
        }
        c
    }).collect()
}

pub fn normalize_cuts(cuts: &Value, clips: &[Value]) -> Vec<Value> {
    let mut out = vec![];
    for c in cuts.as_array().cloned().unwrap_or_default() {
        let id = match c.get("clip_id").or_else(|| c.get("clipId")) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => continue,
        };
        let Some(clip) = clip_by_id(clips, &id) else { continue };
        let (mut start, mut end) = (to_sec(&c["start"]), to_sec(&c["end"]));
        if !start.is_finite() || !end.is_finite() {
            continue;
        }
        let dur = clip.f("duration");
        start = start.min(dur).max(0.0);
        end = end.min(dur).max(0.0);
        if end - start < 0.3 {
            continue;
        }
        let note = if !c.s("note").is_empty() { c.s("note") } else { c.s("reason") };
        out.push(json!({ "clipId": clip["id"], "start": round2(start), "end": round2(end), "note": note }));
    }
    out
}

pub type SilenceMap = HashMap<String, Vec<(f64, f64)>>;

/// move cut points to the nearest pause so sentences aren't cut off
pub fn snap_to_silence(cuts: Vec<Value>, sil: &SilenceMap, clips: &[Value], window: f64) -> Vec<Value> {
    cuts.into_iter().map(|mut c| {
        let list = sil.get(&c.s("clipId")).cloned().unwrap_or_default();
        let dur = clip_by_id(clips, &c.s("clipId")).map(|k| k.f("duration")).unwrap_or(f64::INFINITY);
        let nearest = |t: f64, xs: Vec<f64>| -> Option<f64> {
            let mut best: Option<f64> = None;
            for x in xs {
                if (x - t).abs() <= window && best.map_or(true, |b| (x - t).abs() < (b - t).abs()) { best = Some(x); }
            }
            best
        };
        let ss = nearest(c.f("start"), list.iter().map(|s| s.1).filter(|v| v.is_finite()).collect());
        let se = nearest(c.f("end"), list.iter().map(|s| s.0).collect());
        let mut start = ss.map_or(c.f("start"), |v| (v - 0.1).max(0.0));
        let mut end = se.map_or(c.f("end"), |v| (v + 0.15).min(dur));
        if end - start < 0.3 {
            start = c.f("start");
            end = c.f("end");
        }
        c["start"] = json!(round2(start));
        c["end"] = json!(round2(end));
        c
    }).collect()
}

/// match the total video length to the VO length
pub fn fit_duration(cuts: &[Value], target: f64, clips: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = cuts.to_vec();
    let total = |o: &Vec<Value>| o.iter().map(cut_len).sum::<f64>();
    if out.is_empty() || target <= 0.0 {
        return out;
    }
    let mut diff = target - total(&out);
    if diff < 0.0 {
        // too long: trim proportionally, keeping at least 1 second per cut
        let room: Vec<f64> = out.iter().map(|c| (cut_len(c) - 1.0).max(0.0)).collect();
        let sum: f64 = room.iter().sum();
        let need = (-diff).min(sum);
        if sum > 0.0 {
            for (i, c) in out.iter_mut().enumerate() {
                let e = round2(c.f("end") - need * room[i] / sum * speed(c));
                c["end"] = json!(e);
            }
        }
        while total(&out) > target + 0.3 && out.len() > 1 {
            let over = total(&out) - target;
            let last = out.last_mut().unwrap();
            if cut_len(last) - over >= 0.5 {
                let e = round2(last.f("end") - over * speed(last));
                last["end"] = json!(e);
            } else {
                out.pop();
            }
        }
    } else {
        // too short: extend cuts that still have footage left
        let n = out.len() as f64;
        for pass in 0..2 {
            if diff <= 0.05 { break; }
            for c in out.iter_mut() {
                if diff <= 0.05 { break; }
                let sp = speed(c);
                let dur = clip_by_id(clips, &c.s("clipId")).map(|k| k.f("duration")).unwrap_or(c.f("end"));
                let add = diff.min((dur - c.f("end")) / sp).min(if pass == 0 { (diff / n).max(0.5) } else { diff });
                if add > 0.0 {
                    let e = round2(c.f("end") + add * sp);
                    c["end"] = json!(e);
                    diff -= add;
                }
            }
        }
    }
    out
}

/// no-AI mode: drop silent parts, keep the footage list order
pub fn cuts_without_silence(clips: &[Value], sil: &SilenceMap, pad: f64) -> Vec<Value> {
    let mut out = vec![];
    for clip in clips {
        let dur = clip.f("duration");
        let mut cursor = 0.0;
        let push = |a: f64, b: f64, out: &mut Vec<Value>| {
            let (start, end) = ((a - pad).max(0.0), (b + pad).min(dur));
            if b - a >= 0.35 {
                out.push(json!({ "clipId": clip["id"], "start": round2(start), "end": round2(end), "note": tr!("spoken part") }));
            }
        };
        for (s, e) in sil.get(&clip.s("id")).cloned().unwrap_or_default() {
            push(cursor, s.min(dur), &mut out);
            cursor = e.min(dur);
        }
        push(cursor, dur, &mut out);
    }
    out
}

pub fn split_text(text: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for w in text.split_whitespace() {
        if let Some(last) = out.last_mut() {
            if last.chars().count() + 1 + w.chars().count() <= max {
                last.push(' ');
                last.push_str(w);
                continue;
            }
        }
        out.push(w.to_string());
    }
    out
}

/// split long sentences into short text pieces with proportional timing
pub fn chunk_subs(subs: &[Value]) -> Vec<Value> {
    let mut out = vec![];
    for s in subs {
        let parts = split_text(&s.s("text"), 32);
        let chars: usize = parts.iter().map(|p| p.chars().count()).sum();
        let mut t = s.f("start");
        for p in parts {
            let d = (s.f("end") - s.f("start")) * p.chars().count() as f64 / chars.max(1) as f64;
            out.push(json!({ "start": round2(t), "end": round2(t + d), "text": p }));
            t += d;
        }
    }
    out
}

pub fn subtitles_from_cuts(cuts: &[Value], analyses: &Map<String, Value>) -> Vec<Value> {
    let mut subs = vec![];
    let mut offset = 0.0;
    for c in cuts {
        for s in analyses.get(&c.s("clipId")).map(|a| a.arr("segments")).unwrap_or_default() {
            let a = to_sec(&s["start"]).max(c.f("start"));
            let b = to_sec(&s["end"]).min(c.f("end"));
            let sp = speed(c);
            if !s.s("speech").is_empty() && b - a > 0.3 {
                subs.push(json!({ "start": offset + (a - c.f("start")) / sp, "end": offset + (b - c.f("start")) / sp, "text": s.s("speech") }));
            }
        }
        offset += cut_len(c);
    }
    chunk_subs(&subs)
}

/// spoken parts = the inverse of silent pauses
pub fn speech_spans(silence: &[(f64, f64)], duration: f64) -> Vec<(f64, f64)> {
    let mut out = vec![];
    let mut cursor = 0.0f64;
    let mut list = silence.to_vec();
    list.push((duration, duration));
    for (s, e) in list {
        if s.min(duration) - cursor > 0.15 {
            out.push((round2(cursor), round2(s.min(duration))));
        }
        cursor = cursor.max(e.min(duration));
    }
    out
}

/// VO script -> subtitles: time is spread over the spoken parts by text length
pub fn script_to_subs(script: &str, spans: &[(f64, f64)], duration: f64) -> Vec<Value> {
    static PAUSE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<#[\d.]+#>").unwrap());
    static UND: Lazy<Regex> = Lazy::new(|| Regex::new(r"_{2,}").unwrap());
    static LEAD: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[.,;:!?\s]+").unwrap());
    let clean = UND.replace_all(&PAUSE.replace_all(script, ". "), ". ").to_string();
    // split after punctuation followed by spaces, or at line breaks
    let mut pieces: Vec<String> = vec![];
    let mut cur = String::new();
    let chars: Vec<char> = clean.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\n' {
            pieces.push(std::mem::take(&mut cur));
            while i + 1 < chars.len() && chars[i + 1] == '\n' { i += 1; }
        } else if ch.is_whitespace() && i > 0 && ".!?,;:".contains(chars[i - 1]) {
            pieces.push(std::mem::take(&mut cur));
            while i + 1 < chars.len() && chars[i + 1].is_whitespace() && chars[i + 1] != '\n' { i += 1; }
        } else {
            cur.push(ch);
        }
        i += 1;
    }
    pieces.push(cur);
    let parts: Vec<String> = pieces.iter().map(|s| LEAD.replace(s, "").trim().to_string()).filter(|s| !s.is_empty()).flat_map(|s| split_text(&s, 32)).collect();
    let used: Vec<(f64, f64)> = if spans.is_empty() { vec![(0.0, duration)] } else { spans.to_vec() };
    let speech: f64 = used.iter().map(|(s, e)| e - s).sum();
    let total: usize = parts.iter().map(|p| p.chars().count()).sum();
    // position in "speaking time" -> real time (pauses skipped)
    let real = |mut x: f64, is_end: bool| -> f64 {
        for (s, e) in &used {
            if x < e - s - 1e-6 || (is_end && x <= e - s + 1e-6) { return s + x; }
            x -= e - s;
        }
        used.last().unwrap().1
    };
    let mut done = 0usize;
    parts.into_iter().map(|text| {
        let a = done as f64 / total.max(1) as f64 * speech;
        done += text.chars().count();
        json!({ "start": round2(real(a, false)), "end": round2(real(done as f64 / total.max(1) as f64 * speech, true)), "text": text })
    }).collect()
}

/// emoji are stripped from AI text so the screen and captions stay clean
pub fn strip_emoji(v: Value) -> Value {
    match v {
        Value::String(s) => {
            let out: String = s.chars().filter(|&c| !is_emoji(c)).collect();
            static SP: Lazy<Regex> = Lazy::new(|| Regex::new(r" {2,}").unwrap());
            Value::String(SP.replace_all(&out, " ").trim().to_string())
        }
        Value::Array(a) => Value::Array(a.into_iter().map(strip_emoji).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, strip_emoji(v))).collect()),
        x => x,
    }
}
fn is_emoji(c: char) -> bool {
    let u = c as u32;
    if matches!(c, '©' | '®' | '™') {
        return false;
    }
    matches!(u, 0xFE0F | 0x200D | 0x20E3)
        || (0x1F1E6..=0x1F1FF).contains(&u)
        || (0x1F300..=0x1FAFF).contains(&u)
        || (0x2600..=0x27BF).contains(&u)
        || (0x2B00..=0x2BFF).contains(&u)
        || (0x1F000..=0x1F2FF).contains(&u)
        || u == 0x2122 && false
        || (0x2190..=0x21FF).contains(&u) && false
}

/// top/bottom layout: camera for two people (leftmost & rightmost), each part W x H/2
pub fn split_cams(people: &[Value], sw: f64, sh: f64, w: f64, h: f64) -> Vec<Value> {
    let (a, b) = (&people[0], &people[people.len() - 1]);
    let half = h / 2.0;
    let k = (w / sw).max(half / sh);
    let z = ((w / (sw * k)) / (b.f("x") - a.f("x")).abs().max(0.05) * 1.02).min(2.2).max(1.0);
    [a, b].iter().map(|p| json!({ "x": p["x"], "y": p["y"], "z": crate::util::fix(z, 3) })).collect()
}

/// kinetic text themes: (id, highlight color, style list)
pub fn tema(id: &str) -> Option<(&'static str, Option<Vec<&'static str>>)> {
    Some(match id {
        "campur" => ("#ffd21f", None),
        "podcast" => ("#ffd21f", Some(vec!["kotak", "blur", "pil", "stabilo", "tangga"])),
        "elegan" => ("#e8c27a", Some(vec!["serif", "blur", "miring", "kutip", "tirai"])),
        "energik" => ("#ff5a36", Some(vec!["jatuh", "stempel", "tembak", "belah", "ombak"])),
        "neon" => ("#3df5ff", Some(vec!["neon", "kilau", "isi", "iris", "bayang"])),
        "bersih" => ("#8b9bff", Some(vec!["pil", "tirai", "miring", "blur"])),
        "edukasi" => ("#35e08a", Some(vec!["stabilo", "kotak", "tangga", "pil"])),
        "cerita" => ("#ff8fb1", Some(vec!["kutip", "serif", "bayang", "isi"])),
        _ => return None,
    })
}

/// each word's time is split by its length
pub fn word_times(sub: &Value) -> Vec<(String, f64, f64)> {
    let text = sub.s("text");
    let words: Vec<&str> = text.split_whitespace().collect();
    let chars: usize = words.iter().map(|w| w.chars().count() + 1).sum();
    let mut t = sub.f("start");
    let len = sub.f("end") - sub.f("start");
    words.iter().map(|w| {
        let s = t;
        t += len * (w.chars().count() + 1) as f64 / chars.max(1) as f64;
        (w.to_string(), s, t)
    }).collect()
}
