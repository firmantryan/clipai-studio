//! Speaker-following camera: combines speaker turns (diarization) with faces & mouth movement.
use crate::media;
use crate::util::{check_cancel, fix, V};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

/// voice segments in the range [from, to] of the video; times are returned in footage time
pub async fn diarize(file: &str, from: f64, to: f64, model_dir: &Path, speakers: i32) -> Result<Value> {
    let audio = media::pcm(file, Some(from), Some(to), 16000).await?;
    let seg = model_dir.join("segmentasi.onnx");
    let emb = model_dir.join("suara.onnx");
    if !seg.exists() || !emb.exists() {
        return Err(anyhow!("{}", crate::tr!("The speaker recognition model is missing")));
    }
    // one recognition at a time: the speech engine is heavy and not made for parallel runs
    static ONE: once_cell::sync::Lazy<tokio::sync::Mutex<()>> = once_cell::sync::Lazy::new(|| tokio::sync::Mutex::new(()));
    let _turn = ONE.lock().await;
    check_cancel()?;
    let list = tokio::task::spawn_blocking(move || -> Result<Vec<(f64, f64, i64)>> {
        if audio.len() <= 16000 {
            return Ok(vec![]);
        }
        let cfg = sherpa_rs::diarize::DiarizeConfig {
            num_clusters: Some(if speakers > 0 { speakers } else { -1 }),
            threshold: Some(0.5),
            min_duration_on: Some(0.25),
            min_duration_off: Some(0.4),
            provider: Some("cpu".into()),
            debug: false,
        };
        let mut sd = sherpa_rs::diarize::Diarize::new(&seg, &emb, cfg).map_err(|e| anyhow!("{e}"))?;
        let out = sd.compute(audio, None).map_err(|e| anyhow!("{e}"))?;
        Ok(out.into_iter().map(|s| (fix(s.start as f64, 2), fix(s.end as f64, 2), s.speaker as i64)).collect())
    })
    .await??;
    Ok(Value::Array(list.into_iter().map(|(s, e, k)| json!({ "start": fix(s + from, 2), "end": fix(e + from, 2), "speaker": k })).collect()))
}

fn med(a: &[f64]) -> f64 {
    let mut v = a.to_vec();
    v.sort_by(|x, y| x.partial_cmp(y).unwrap());
    v[v.len() / 2]
}
fn mean(a: &[f64]) -> f64 {
    if a.is_empty() { 0.0 } else { a.iter().sum::<f64>() / a.len() as f64 }
}

#[derive(Clone, Debug)]
pub struct Person {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub motion: f64,
}

/// people = face groups by horizontal position, sorted left to right (max 3)
pub fn find_people(points: &[&Value]) -> Vec<Person> {
    struct G { x: f64, xs: Vec<f64>, ys: Vec<f64>, ws: Vec<f64>, talks: Vec<f64> }
    let mut groups: Vec<G> = vec![];
    for p in points {
        for f in p.arr("faces") {
            let i = match groups.iter().position(|g| (g.x - f.f("x")).abs() < 0.13) {
                Some(i) => i,
                None => { groups.push(G { x: f.f("x"), xs: vec![], ys: vec![], ws: vec![], talks: vec![] }); groups.len() - 1 }
            };
            let g = &mut groups[i];
            g.xs.push(f.f("x")); g.ys.push(f.f("y")); g.ws.push(f.f("w")); g.talks.push(f.f("talk"));
            g.x = mean(&g.xs);
        }
    }
    let seen = points.iter().filter(|p| !p.arr("faces").is_empty()).count() as f64;
    let min = 3f64.max(seen * 0.12);
    let mut real: Vec<&G> = groups.iter().filter(|g| g.xs.len() as f64 >= min).collect();
    if real.is_empty() { real = groups.iter().collect(); }
    real.sort_by(|a, b| b.xs.len().cmp(&a.xs.len()));
    real.truncate(3);
    real.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
    let mut people: Vec<Person> = real.iter().map(|g| {
        let m = mean(&g.talks);
        Person { x: fix(med(&g.xs), 3), y: fix(med(&g.ys).max(0.15), 3), w: fix(mean(&g.ws), 3), motion: if m != 0.0 { m } else { 1.0 } }
    }).collect();
    // don't exaggerate a person who stays silent through this whole angle when comparing
    let top = people.iter().map(|p| p.motion).fold(f64::MIN, f64::max);
    for p in people.iter_mut() { p.motion = p.motion.max(3.0).max(0.4 * top); }
    people
}

fn face_of(point: &Value, person: &Person) -> Option<Value> {
    let mut best: Option<Value> = None;
    for f in point.arr("faces") {
        if (f.f("x") - person.x).abs() < 0.13 && best.as_ref().map_or(true, |b| (f.f("x") - person.x).abs() < (b.f("x") - person.x).abs()) {
            best = Some(f);
        }
    }
    best
}

fn seg_ids(segs: &[Value]) -> Vec<i64> {
    let mut ids = vec![];
    for s in segs {
        let k = s["speaker"].as_i64().unwrap_or(0);
        if !ids.contains(&k) { ids.push(k); }
    }
    ids
}

/// which person voice i belongs to: whose mouth moves the most while that voice is heard
fn assign(points: &[&Value], segs: &[Value], people: &[Person]) -> HashMap<i64, usize> {
    let ids = seg_ids(segs);
    let spk = |s: &Value| s["speaker"].as_i64().unwrap_or(0);
    let score: Vec<Vec<f64>> = ids.iter().map(|&id| {
        let solo: Vec<&&Value> = points.iter().filter(|p| {
            let t = p.f("t");
            segs.iter().any(|s| spk(s) == id && t >= s.f("start") && t < s.f("end")) && !segs.iter().any(|s| spk(s) != id && t >= s.f("start") && t < s.f("end"))
        }).collect();
        people.iter().map(|person| mean(&solo.iter().filter_map(|p| face_of(p, person)).map(|f| f.f("talk") / person.motion).collect::<Vec<_>>())).collect()
    }).collect();
    // try every pairing that doesn't share a person, take the highest total
    let mut best: Option<(f64, Vec<usize>)> = None;
    fn walk(i: usize, used: &mut Vec<usize>, pick: &mut Vec<usize>, total: f64, n: usize, score: &[Vec<f64>], best: &mut Option<(f64, Vec<usize>)>) {
        if i == score.len() {
            if best.as_ref().map_or(true, |b| total > b.0) { *best = Some((total, pick.clone())); }
            return;
        }
        let free: Vec<usize> = (0..n).filter(|k| !used.contains(k)).collect();
        let list = if free.is_empty() { (0..n).collect() } else { free };
        for k in list {
            used.push(k); pick.push(k);
            walk(i + 1, used, pick, total + score[i][k], n, score, best);
            used.pop(); pick.pop();
        }
    }
    if !people.is_empty() && !ids.is_empty() && ids.len() <= 4 {
        walk(0, &mut vec![], &mut vec![], 0.0, people.len(), &score, &mut best);
    }
    ids.iter().enumerate().map(|(i, &id)| (id, best.as_ref().map(|b| b.1[i]).unwrap_or(0))).collect()
}

#[derive(Clone, Debug, PartialEq)]
enum Who { None, One(usize), Both }

fn who_json(w: &Who) -> Value {
    match w { Who::None => Value::Null, Who::One(k) => json!(k), Who::Both => json!("both") }
}

/// list of camera scenes: {s, e, who, people} with who = person number, 'both', or null (no face)
/// source videos that switch angles are processed per angle: people sit in different places in each angle
pub fn shots(track: &[Value], segs: &[Value], from: f64, to: f64, both: bool, scenes: &[f64]) -> Value {
    let mut edges = vec![from];
    edges.extend(scenes.iter().copied().filter(|&t| t > from + 0.3 && t < to - 0.3));
    edges.push(to);
    let mut all = vec![];
    let mut main: Vec<Value> = vec![];
    for k in 0..edges.len() - 1 {
        let (people, list) = shots_one(track, segs, edges[k], edges[k + 1], both, 0.25, 1.1);
        let pj: Vec<Value> = people.iter().map(|p| json!({ "x": p.x, "y": p.y, "w": p.w })).collect();
        for (s, e, w) in list {
            all.push(json!({ "s": s, "e": e, "who": who_json(&w), "people": pj }));
        }
        if pj.len() > main.len() { main = pj; }
    }
    let points: Vec<Value> = track.iter().filter(|p| p.f("t") >= from - 0.01 && p.f("t") <= to + 0.01).cloned().collect();
    json!({ "people": main, "shots": all, "points": points })
}

fn shots_one(track: &[Value], segs: &[Value], from: f64, to: f64, both: bool, step: f64, min_shot: f64) -> (Vec<Person>, Vec<(f64, f64, Who)>) {
    let points: Vec<&Value> = track.iter().filter(|p| p.f("t") >= from - 0.01 && p.f("t") < to).collect();
    let people = find_people(&points);
    if people.is_empty() {
        return (vec![], vec![(from, to, Who::None)]);
    }
    let owner = assign(&points, segs, &people);
    let mut grid: Vec<(f64, Who)> = vec![];
    let mut last = Who::None;
    for p in &points {
        let t = p.f("t");
        let mut active: Vec<usize> = vec![];
        for s in segs {
            if t >= s.f("start") - 0.05 && t < s.f("end") {
                let o = *owner.get(&s["speaker"].as_i64().unwrap_or(0)).unwrap_or(&0);
                if !active.contains(&o) { active.push(o); }
            }
        }
        let faces: Vec<Option<Value>> = people.iter().map(|person| face_of(p, person)).collect();
        let visible: Vec<bool> = faces.iter().map(|f| f.is_some()).collect();
        let lively = people.iter().enumerate().filter(|(k, person)| faces[*k].as_ref().map_or(false, |f| f.f("talk") > 6f64.max(person.motion * 1.8))).count();
        let vis_n = visible.iter().filter(|v| **v).count();
        let mut who = Who::None;
        if both && vis_n >= 2 && (active.len() >= 2 || lively >= 2) {
            who = Who::Both;
        } else if !active.is_empty() {
            who = match last { Who::One(l) if active.contains(&l) => Who::One(l), _ => Who::One(active[0]) };
        } else if segs.is_empty() {
            // no voice data: follow the most active mouth
            let ts: Vec<f64> = people.iter().enumerate().map(|(k, person)| faces[k].as_ref().map_or(-1.0, |f| f.f("talk") / person.motion)).collect();
            let mx = ts.iter().cloned().fold(f64::MIN, f64::max);
            if mx > 1.2 { who = Who::One(ts.iter().position(|v| *v == mx).unwrap()); }
        }
        if who == Who::None { who = last.clone(); }
        // cross-check: the voice points to a person whose mouth is still while another person's mouth clearly moves
        if let Who::One(w) = who {
            if people.len() > 1 {
                let near: Vec<&&Value> = points.iter().filter(|q| (q.f("t") - t).abs() <= 0.65).collect();
                let level: Vec<f64> = people.iter().map(|person| mean(&near.iter().filter_map(|q| face_of(q, person)).map(|f| f.f("talk") / person.motion).collect::<Vec<_>>())).collect();
                let mx = level.iter().cloned().fold(f64::MIN, f64::max);
                let top = level.iter().position(|v| *v == mx).unwrap_or(0);
                if top != w && level[w] < 0.35 && level[top] > 0.9 { who = Who::One(top); }
            }
        }
        // that person isn't visible (the video switched angles): use the face that is there
        if let Who::One(w) = who {
            if !visible[w] && vis_n > 0 { who = Who::One(visible.iter().position(|v| *v).unwrap()); }
        }
        if who == Who::None { who = Who::One(visible.iter().position(|v| *v).unwrap_or(0)); }
        grid.push((t, who.clone()));
        last = who;
    }
    let mut runs: Vec<(f64, f64, Who)> = vec![];
    for (t, w) in grid {
        match runs.last_mut() {
            Some(r) if r.2 == w => r.1 = t + step,
            _ => runs.push((t, t + step, w)),
        }
    }
    // very short scenes are merged so the camera doesn't jump around
    let mut i = 0;
    while i < runs.len() && runs.len() > 1 {
        let min = if runs[i].2 == Who::Both { 0.75 } else { min_shot };
        if runs[i].1 - runs[i].0 >= min { i += 1; continue; }
        if i > 0 { runs[i - 1].1 = runs[i].1; runs.remove(i); } else { runs[1].0 = runs[0].0; runs.remove(0); }
        let mut merged: Vec<(f64, f64, Who)> = vec![];
        for x in runs.drain(..) {
            match merged.last_mut() { Some(p) if p.2 == x.2 => p.1 = x.1, _ => merged.push(x) }
        }
        runs = merged;
        i = 0;
    }
    if !runs.is_empty() {
        runs[0].0 = from;
        let n = runs.len();
        runs[n - 1].1 = to;
    }
    (people.into_iter().map(|p| Person { motion: 0.0, ..p }).collect(), runs)
}

/// each person's position in one cut (following the angle being shown)
pub fn people_at(info: &Value, from: f64, to: f64) -> Vec<Value> {
    let mid = (from + to) / 2.0;
    let shots = info.arr("shots");
    let shot = shots.iter().find(|x| mid >= x.f("s") && mid < x.f("e")).or(shots.last());
    let list = shot.map(|s| s.arr("people")).unwrap_or_else(|| info.arr("people"));
    let (ss, se) = shot.map(|s| (s.f("s"), s.f("e"))).unwrap_or((from, to));
    let points = info.arr("points");
    let inside: Vec<&Value> = points.iter().filter(|p| p.f("t") >= from.max(ss) - 0.1 && p.f("t") <= to.min(se) + 0.1).collect();
    list.iter().map(|pv| {
        let person = Person { x: pv.f("x"), y: pv.f("y"), w: pv.f("w"), motion: 1.0 };
        let fs: Vec<Value> = inside.iter().filter_map(|p| face_of(p, &person)).collect();
        if fs.is_empty() {
            json!({ "x": person.x, "y": person.y })
        } else {
            json!({ "x": fix(med(&fs.iter().map(|f| f.f("x")).collect::<Vec<_>>()), 3), "y": fix(med(&fs.iter().map(|f| f.f("y")).collect::<Vec<_>>()).max(0.15), 3) })
        }
    }).collect()
}
