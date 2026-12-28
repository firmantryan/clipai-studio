//! Long video (podcast, talk) -> several short clips ready to post
use crate::lokal::bare as clean;
use crate::util::{fix, lang, V};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashSet;

pub static FILLER: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(e+[hm]*|em+|hm+|u+m+|u+h+|a+h+|eh+m*|mm+)[.,!?…]*$").unwrap());

#[derive(Clone, Debug)]
pub struct Word {
    pub w: String,
    pub s: f64,
    pub e: f64,
    pub laugh: f64,
}
pub fn words_of(v: &Value) -> Vec<Word> {
    v.as_array().cloned().unwrap_or_default().iter().map(|x| Word { w: x.s("w"), s: x.f("s"), e: x.f("e"), laugh: x.f("laugh") }).collect()
}

#[derive(Clone, Debug)]
pub struct Sen {
    pub id: usize,
    pub s: f64,
    pub e: f64,
    pub w0: usize,
    pub w1: usize,
    pub text: String,
    pub laugh: f64,
}

fn mmss(t: f64) -> String {
    format!("{}:{:02}", (t / 60.0).floor(), (t % 60.0).floor() as i64)
}

/// words -> sentences (break at full stop/question/exclamation, long pause, or when too long)
pub fn sentences(words: &[Word]) -> Vec<Sen> {
    static LAUGH: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(haha|wkwk|hehe)").unwrap());
    let mut out = vec![];
    let mut cur: Option<(Sen, Vec<String>)> = None;
    for (i, w) in words.iter().enumerate() {
        let c = cur.get_or_insert_with(|| (Sen { id: out.len(), s: w.s, e: w.e, w0: i, w1: i, text: String::new(), laugh: 0.0 }, vec![]));
        c.1.push(w.w.clone());
        c.0.e = w.e;
        c.0.w1 = i;
        if w.laugh > 0.0 || LAUGH.is_match(&w.w) {
            c.0.laugh += 1.0;
        }
        let next = words.get(i + 1);
        if next.is_none() || w.w.ends_with(['.', '?', '!', '…']) || next.unwrap().s - w.e > 0.9 || c.1.len() >= 24 {
            let (mut s, list) = cur.take().unwrap();
            s.text = list.join(" ");
            out.push(s);
        }
    }
    out
}

pub fn sen_json(list: &[Sen]) -> Value {
    Value::Array(list.iter().map(|s| json!({ "s": s.s, "e": s.e, "text": s.text })).collect())
}

pub struct PromptOpt<'a> {
    pub count: usize,
    pub all: bool,
    pub min: f64,
    pub max: f64,
    pub brolls: &'a [Value],
    pub brief: &'a str,
    pub jenis: &'a str,
}

pub fn prompt(list: &[Sen], o: &PromptOpt) -> String {
    let j = crate::jenis::get(o.jenis);
    // the (laughs) marker helps the AI find funny parts
    let lines = list.iter().map(|s| format!("[{}] {} {}{}", s.id, mmss(s.s), s.text, if s.laugh > 0.0 { " (laughs)" } else { "" })).collect::<Vec<_>>().join("\n");
    let br = if o.brolls.is_empty() {
        String::new()
    } else {
        let l: Vec<String> = o.brolls.iter().enumerate().map(|(i, b)| format!("B{i}: {}{}", b.s("name"), if b.s("note").is_empty() { String::new() } else { format!(" - {}", b.s("note")) })).collect();
        format!("\nExtra footage (b-roll) that can be inserted when the words match:\n{}\n", l.join("\n"))
    };
    let ui = if lang() == "id" { "Indonesian" } else { "English" };
    let kind = if !j.ai.is_empty() { format!("CLIP TYPE WANTED: {}. {} If there are few parts of this type, still pick the closest ones and give them a lower score.\n", j.name, j.ai) } else { String::new() };
    let brief = if !o.brief.is_empty() { format!("Instructions from the video owner: {}\n", o.brief) } else { String::new() };
    let pick = if o.all { "Pick ALL parts worth turning into short clips (score 6 or higher), as many as there are.".to_string() } else { format!("Pick the {} BEST parts to turn into short clips.", o.count) };
    let fit = if !j.ai.is_empty() { format!(" and how well it fits the type {}", j.name) } else { String::new() };
    let bl = if o.brolls.is_empty() { "" } else { "- broll: list of {\"line\": line number, \"clip\": \"B0\"} only if it truly fits, max 3\n" };
    let bj = if o.brolls.is_empty() { "" } else { ",\"broll\":[]" };
    format!("You are a professional short-form clip editor for TikTok, Reels, and Shorts.
Below is the transcript of a long video. Each line: [number] minutes:seconds sentence.
{kind}{brief}
{pick} Requirements:
- opens with a sentence that grabs attention right away (a hook), not small talk
- one complete idea that makes sense without other context
- has insight, emotion, humor, a story, or a quotable line
- ends on a finished sentence
- {}-{} seconds long (see the time on each line), no overlaps
{br}
For each clip give:
- start, end: first and last line numbers (inclusive)
- title: short title for the file name
- hook: big on-screen text for the first 3 seconds, max 6 words, mark the 1 most important word with *asterisks*
- keywords: 4-10 important words EXACTLY as written in the transcript, to be enlarged on screen
- caption: a casual 1-2 sentence post caption
- hashtags: 5 hashtags without spaces
- score: 1-10, how likely it is to go viral{fit}
- why: a short reason
{bl}
LANGUAGE: write title, hook, caption, and hashtags in the SAME language as the transcript. Write \"why\" in {ui}.
Reply ONLY with JSON: {{\"clips\":[{{\"start\":0,\"end\":0,\"title\":\"\",\"hook\":\"\",\"keywords\":[],\"caption\":\"\",\"hashtags\":[],\"score\":0,\"why\":\"\"{bj}}}]}}

TRANSCRIPT:
{lines}", crate::util::num(o.min), crate::util::num(o.max))
}

fn numv(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => s.trim().parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}
fn strv(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

/// clean up the AI answer: valid line numbers, sensible lengths, no overlaps
pub fn valid_picks(clips: &[Value], list: &[Sen], min: f64, max: f64) -> Vec<Value> {
    let mut picks: Vec<Value> = vec![];
    if list.is_empty() {
        return picks;
    }
    let mut sorted = clips.to_vec();
    let sc = |c: &Value| { let n = numv(&c["score"]); if n.is_finite() { n } else { 0.0 } };
    sorted.sort_by(|x, y| sc(y).partial_cmp(&sc(x)).unwrap());
    let n = list.len() as i64;
    for c in sorted {
        let (a, b) = (numv(&c["start"]), numv(&c["end"]));
        if !a.is_finite() || !b.is_finite() {
            continue;
        }
        let a = (a.round() as i64).clamp(0, n - 1) as usize;
        let mut b = (b.round() as i64).min(n - 1).max(a as i64) as usize;
        // too short: add the next sentence; too long: remove from the end
        while list[b].e - list[a].s < min * 0.8 && b < list.len() - 1 {
            b += 1;
        }
        while list[b].e - list[a].s > max * 1.25 && b > a {
            b -= 1;
        }
        if picks.iter().any(|p| !(b < p.f("a") as usize || a > p.f("b") as usize)) {
            continue;
        }
        let title = { let t = strv(&c["title"]); if t.is_empty() { tr!("Clip {0}", picks.len() + 1) } else { t } };
        let tags: Vec<String> = c.arr("hashtags").iter().map(|h| format!("#{}", strv(h).trim_start_matches('#').split_whitespace().collect::<String>())).take(8).collect();
        let broll: Vec<Value> = c.arr("broll").into_iter().filter(|x| numv(&x["line"]).is_finite()).collect();
        picks.push(json!({ "a": a, "b": b, "s": list[a].s, "e": list[b].e, "title": crate::util::head(&title, 80), "hook": crate::util::head(&strv(&c["hook"]), 80),
            "keywords": c.arr("keywords").iter().map(strv).take(12).collect::<Vec<_>>(), "caption": strv(&c["caption"]), "hashtags": tags,
            "score": sc(&c).clamp(0.0, 10.0), "why": strv(&c["why"]), "broll": broll }));
    }
    picks.sort_by(|x, y| y.f("score").partial_cmp(&x.f("score")).unwrap());
    picks
}

/// long transcripts are split every ~6 minutes so the AI doesn't skip the later parts
pub fn chunks(list: &[Sen], seconds: f64) -> Vec<Vec<Sen>> {
    let mut out: Vec<Vec<Sen>> = vec![];
    let mut cur: Vec<Sen> = vec![];
    for s in list {
        if !cur.is_empty() && s.e - cur[0].s > seconds {
            out.push(std::mem::take(&mut cur));
        }
        cur.push(s.clone());
    }
    if !cur.is_empty() {
        if !out.is_empty() && cur.last().unwrap().e - cur[0].s < 120.0 {
            out.last_mut().unwrap().extend(cur);
        } else {
            out.push(cur);
        }
    }
    out
}

/// used parts: drop "umm" and long pauses
pub fn keep_ranges(words: &[Word], s: f64, e: f64, gap: f64, pad: f64, fillers: bool) -> Vec<(f64, f64)> {
    let mut ranges: Vec<(f64, f64)> = vec![];
    for w in words {
        if w.e <= s || w.s >= e {
            continue;
        }
        if fillers && FILLER.is_match(&w.w) {
            continue;
        }
        match ranges.last_mut() {
            Some(last) if w.s - last.1 <= gap => last.1 = w.e,
            _ => ranges.push((w.s, w.e)),
        }
    }
    (0..ranges.len())
        .map(|i| {
            let (a, b) = ranges[i];
            let a = (s - 0.05).max(a - pad).max(if i > 0 { ranges[i - 1].1 + 0.01 } else { f64::NEG_INFINITY });
            let b = (e + 0.25).min(b + pad + 0.05);
            (fix(a.max(0.0), 3), fix(b, 3))
        })
        .collect()
}

/// time in footage -> time on the timeline
pub fn mapper(cuts: &[Value]) -> impl Fn(f64) -> f64 {
    let mut off = 0.0;
    let table: Vec<(f64, f64, f64, f64)> = cuts
        .iter()
        .map(|c| {
            let sp = crate::plan::speed(c);
            let row = (c.f("start"), c.f("end"), sp, off);
            off += (c.f("end") - c.f("start")) / sp;
            row
        })
        .collect();
    let total = off;
    move |t: f64| {
        for &(s, e, sp, o) in &table {
            if t >= s - 0.001 && t <= e + 0.001 {
                return o + (t - s) / sp;
            }
        }
        table.iter().find(|r| r.0 > t).map(|r| r.3).unwrap_or(total)
    }
}

/// sentence -> short text pieces (3-6 words) with per-word timing
fn phrases<'a>(words: &'a [Word], ranges: &[(f64, f64)], keys: &HashSet<String>) -> Vec<(Vec<&'a Word>, String)> {
    static JOIN: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(dan|tapi|terus|jadi|karena|kalau|yang)$").unwrap());
    static PUNCT: Lazy<Regex> = Lazy::new(|| Regex::new(r"[.,!?…]+$").unwrap());
    let used: Vec<&Word> = words.iter().filter(|w| ranges.iter().any(|(a, b)| w.s >= a - 0.02 && w.e <= b + 0.08) && !FILLER.is_match(&w.w)).collect();
    let mut out: Vec<Vec<&Word>> = vec![];
    let mut cur: Vec<&Word> = vec![];
    for (i, w) in used.iter().enumerate() {
        cur.push(w);
        let next = used.get(i + 1);
        let stop = match next {
            None => true,
            Some(n) => w.w.ends_with(['.', '?', '!', ',', '…']) || cur.len() >= 6 || n.s - w.e > 0.35 || (cur.len() >= 3 && JOIN.is_match(&clean(&n.w))),
        };
        if stop {
            out.push(std::mem::take(&mut cur));
        }
    }
    out.into_iter()
        .map(|list| {
            // one keyword per piece, marked with *asterisks*
            let k = list.iter().position(|w| keys.contains(&clean(&w.w)));
            let text = list
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    if Some(i) == k {
                        let p = PUNCT.find(&w.w).map(|m| m.as_str()).unwrap_or("");
                        format!("*{}*{}", PUNCT.replace(&w.w, ""), p)
                    } else {
                        w.w.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            (list, text)
        })
        .collect()
}

/// one chosen clip -> cuts, text, camera
pub fn build(clip_id: &Value, words: &[Word], pick: &Value, face: Option<&[Value]>, speaker: Option<&Value>, scenes: &[f64], opt: &Value) -> (Vec<Value>, Vec<Value>) {
    let camera = opt.get("camera") != Some(&Value::Bool(false));
    let fillers = opt.get("fillers") != Some(&Value::Bool(false));
    let gap = if opt.get("tight") == Some(&Value::Bool(false)) { 1.2 } else { 0.4 };
    let ranges = keep_ranges(words, pick.f("s"), pick.f("e"), gap, 0.08, fillers);
    let mut cuts: Vec<Value> = vec![];
    for (start, end) in &ranges {
        // very short cuts are merged into the previous one so they don't flicker
        if let Some(last) = cuts.last_mut() {
            if end - start < 0.35 {
                last["end"] = json!(end);
                continue;
            }
        }
        cuts.push(json!({ "clipId": clip_id, "start": start, "end": end, "note": "", "transition": "none" }));
    }
    let shots = speaker.map(|s| s.arr("shots")).unwrap_or_default();
    // cut again exactly at speaker changes and source-video angle changes
    let mut marks_all: Vec<f64> = shots.iter().map(|x| x.f("s")).chain(scenes.iter().copied()).collect();
    marks_all.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if camera && !marks_all.is_empty() {
        cuts = cuts
            .into_iter()
            .flat_map(|c| {
                let (cs, ce) = (c.f("start"), c.f("end"));
                // angle changes are always cut (even short ones), so no frames from another angle slip in
                let marks: Vec<f64> = marks_all.iter().copied().filter(|t| if scenes.contains(t) { t - cs >= 0.05 && ce - t >= 0.05 } else { t - cs >= 0.4 && ce - t >= 0.4 }).collect();
                let mut edges = vec![cs];
                for (i, t) in marks.iter().enumerate() {
                    if i == 0 || t - marks[i - 1] >= 0.4 {
                        edges.push(*t);
                    }
                }
                edges.push(ce);
                (1..edges.len())
                    .map(|i| {
                        let mut x = c.clone();
                        x["start"] = json!(fix(edges[i - 1], 3));
                        x["end"] = json!(fix(edges[i], 3));
                        x
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
    }
    // camera: follow the speaker, change framing (zoom) at each cut
    if camera {
        const ZOOM: [f64; 4] = [1.0, 1.18, 1.0, 1.3];
        let mut step = 0usize;
        let mut last_z = 1.0;
        let mut last_who = Value::Null;
        for i in 0..cuts.len() {
            let (cs, ce) = (cuts[i].f("start"), cuts[i].f("end"));
            let len = ce - cs;
            let mid = (cs + ce) / 2.0;
            if i == 0 || len >= 1.1 {
                step += 1;
            }
            let mut z = if i == 0 { 1.12 } else if len < 1.1 { last_z } else { ZOOM[step % 4] };
            let shot = shots.iter().find(|x| mid >= x.f("s") && mid < x.f("e")).or(shots.last());
            let scene_face = match (face, shot) {
                (Some(f), None) => crate::face::focus(f, cs, ce),
                _ => None,
            };
            let c = &mut cuts[i];
            if shot.map_or(false, |s| s.arr("people").is_empty()) || (shot.is_none() && face.is_some() && !scenes.is_empty() && scene_face.is_none()) {
                // angles without faces (table, b-roll in the source video): full frame on a blurred background, not an empty crop
                c["cam"] = json!({ "x": 0.5, "y": 0.45, "z": 1 });
                c["fit"] = json!("blur");
                c["who"] = json!("utuh");
                last_who = json!("utuh");
            } else if let Some(shot) = shot {
                let people = crate::speaker::people_at(speaker.unwrap(), cs, ce);
                if !people.is_empty() {
                    c["people"] = json!(people);
                }
                let who: Value = if shot.s("who") == "both" && people.len() > 1 { json!("both") } else if shot["who"].is_number() { shot["who"].clone() } else { json!(0) };
                if who != last_who {
                    z = z.min(1.12);
                }
                last_who = who.clone();
                c["who"] = who.clone();
                let both = who == json!("both");
                let (px, py) = if people.is_empty() {
                    (0.5, 0.42)
                } else if both {
                    let (a, b) = (&people[0], &people[people.len() - 1]);
                    ((a.f("x") + b.f("x")) / 2.0, (a.f("y") + b.f("y")) / 2.0)
                } else {
                    let p = people.get(who.as_u64().unwrap_or(0) as usize).unwrap_or(&people[0]);
                    (p.f("x"), p.f("y"))
                };
                c["cam"] = json!({ "x": fix(px, 3), "y": fix(py.max(0.2), 3), "z": if both { 1.0 } else { z } });
                if both {
                    c["split"] = json!(true);
                }
            } else {
                let f = scene_face.or_else(|| face.and_then(|f| crate::face::focus(f, cs, ce)));
                c["cam"] = match f {
                    Some(f) => json!({ "x": f["x"], "y": f.f("y").max(0.2), "z": z }),
                    None => json!({ "x": 0.5, "y": 0.42, "z": z }),
                };
            }
            last_z = z;
        }
    }
    let map = mapper(&cuts);
    let keys: HashSet<String> = pick.arr("keywords").iter().flat_map(|k| k.as_str().unwrap_or("").split_whitespace().map(clean).collect::<Vec<_>>()).filter(|k| k.chars().count() > 2).collect();
    let mut subs: Vec<Value> = vec![];
    for (list, text) in phrases(words, &ranges, &keys) {
        let start = map(list[0].s);
        let end = map(list[list.len() - 1].e) + 0.12;
        if end - start < 0.25 {
            continue;
        }
        if let Some(prev) = subs.last_mut() {
            if prev.f("end") > start {
                let v = (prev.f("start") + 0.2).max(start);
                prev["end"] = json!(v);
            }
        }
        let ws: Vec<Value> = list.iter().map(|w| json!({ "s": fix((map(w.s) - start + 0.04).max(0.0), 3) })).collect();
        subs.push(json!({ "start": fix((start - 0.04).max(0.0), 3), "end": fix(end, 3), "text": text, "words": ws, "wd": fix(end - start + 0.04, 3) }));
    }
    for k in 0..subs.len() {
        subs[k]["seed"] = json!(k);
        if k + 1 < subs.len() && subs[k].f("end") > subs[k + 1].f("start") {
            let v = subs[k + 1]["start"].clone();
            subs[k]["end"] = v;
        }
    }
    (cuts, subs)
}

/// b-roll: picture from other footage, audio stays from the person speaking
pub fn add_broll(cuts: &mut Vec<Value>, pick: &Value, brolls: &[Value], list: &[Sen]) {
    let mut used = 0;
    for b in pick.arr("broll") {
        let idx: usize = b.s("clip").chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(usize::MAX);
        let line = numv(&b["line"]);
        let (Some(clip), Some(sen)) = (brolls.get(idx), if line >= 0.0 { list.get(line as usize) } else { None }) else { continue };
        if used >= 3 {
            continue;
        }
        // cut exactly at that sentence, max 3 seconds
        let t0 = sen.s;
        let t1 = (sen.e + 0.3).min(t0 + 3f64.min(clip.f("duration") - 0.3));
        let mut i = 0;
        while i < cuts.len() {
            let c = cuts[i].clone();
            let (cs, ce) = (c.f("start"), c.f("end"));
            if ce <= t0 || cs >= t1 || !c["broll"].is_null() {
                i += 1;
                continue;
            }
            let (a, z) = (cs.max(t0), ce.min(t1));
            if z - a < 0.4 {
                i += 1;
                continue;
            }
            let mut parts = vec![];
            if a - cs >= 0.3 {
                let mut p = c.clone();
                p["end"] = json!(fix(a, 3));
                parts.push(p);
            }
            let mut mid = c.clone();
            mid["start"] = json!(fix(a, 3));
            mid["end"] = json!(fix(z, 3));
            mid["broll"] = json!({ "clipId": clip["id"], "start": fix((0.3 + (a - t0)).min(clip.f("duration") - (z - a) - 0.05).max(0.0), 3) });
            parts.push(mid);
            if ce - z >= 0.3 {
                let mut p = c.clone();
                p["start"] = json!(fix(z, 3));
                p["transition"] = json!("none");
                parts.push(p);
            } else {
                let n = parts.len();
                parts[n - 1]["end"] = json!(ce);
            }
            if parts[0].f("start") != cs {
                parts[0]["start"] = json!(cs);
            }
            let n = parts.len();
            cuts.splice(i..=i, parts);
            i += n;
        }
        used += 1;
    }
    // b-roll in & out with a soft blur (like popular podcast videos)
    for i in 1..cuts.len() {
        let len = |c: &Value| c.f("end") - c.f("start");
        if cuts[i]["broll"].is_null() != cuts[i - 1]["broll"].is_null() && len(&cuts[i]) > 0.5 && len(&cuts[i - 1]) > 0.5 {
            cuts[i]["transition"] = json!("gl:fx_blurcut");
        }
    }
}
