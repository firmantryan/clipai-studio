//! Face detection on this computer (Haar cascade, same model and method as OpenCV) for the auto camera.
//! Result: face positions over time + how active the mouth is (to guess who is speaking).
use crate::media;
use crate::util::{fix, V};
use anyhow::Result;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};

const FPS: f64 = 4.0;
const W: usize = 320;

struct Node {
    feature: usize,
    threshold: f32,
    left: f32,
    right: f32,
}
struct Stage {
    threshold: f32,
    nodes: Vec<Node>,
}
struct Feature {
    rects: Vec<(i32, i32, i32, i32, f32)>,
}
struct Cascade {
    win_w: i32,
    win_h: i32,
    stages: Vec<Stage>,
    features: Vec<Feature>,
}

static CASCADE: Lazy<Cascade> = Lazy::new(|| parse(include_str!("../../src/core/model/haarcascade_frontalface_default.xml")));

fn parse(xml: &str) -> Cascade {
    let num = |s: &str| -> Vec<f64> { s.replace("<_>", " ").replace("</_>", " ").split_whitespace().filter_map(|x| x.parse().ok()).collect() };
    let tag = |name: &str| Regex::new(&format!(r"(?s)<{name}>(.*?)</{name}>")).unwrap();
    let win_w = tag("width").captures(xml).map(|c| c[1].trim().parse().unwrap()).unwrap_or(24);
    let win_h = tag("height").captures(xml).map(|c| c[1].trim().parse().unwrap()).unwrap_or(24);
    let stages_txt = &xml[xml.find("<stages>").unwrap()..xml.find("</stages>").unwrap()];
    let head = Regex::new(r"(?s)<maxWeakCount>(\d+)</maxWeakCount>\s*<stageThreshold>(.*?)</stageThreshold>").unwrap();
    let nodes: Vec<Vec<f64>> = tag("internalNodes").captures_iter(stages_txt).map(|c| num(&c[1])).collect();
    let leaves: Vec<Vec<f64>> = tag("leafValues").captures_iter(stages_txt).map(|c| num(&c[1])).collect();
    let mut k = 0;
    let mut stages = vec![];
    for c in head.captures_iter(stages_txt) {
        let n: usize = c[1].parse().unwrap();
        let threshold: f32 = c[2].trim().parse().unwrap();
        let mut list = vec![];
        for _ in 0..n {
            let (nd, lf) = (&nodes[k], &leaves[k]);
            list.push(Node { feature: nd[2] as usize, threshold: nd[3] as f32, left: lf[0] as f32, right: lf[1] as f32 });
            k += 1;
        }
        stages.push(Stage { threshold, nodes: list });
    }
    let feats_txt = &xml[xml.find("<features>").unwrap()..];
    let features = tag("rects")
        .captures_iter(feats_txt)
        .map(|c| {
            let v = num(&c[1]);
            Feature { rects: v.chunks(5).filter(|r| r.len() == 5).map(|r| (r[0] as i32, r[1] as i32, r[2] as i32, r[3] as i32, r[4] as f32)).collect() }
        })
        .collect();
    Cascade { win_w, win_h, stages, features }
}

/// bilinear resize of a grayscale image
fn resize(src: &[u8], w: usize, h: usize, nw: usize, nh: usize) -> Vec<u8> {
    let mut out = vec![0u8; nw * nh];
    let sx = w as f32 / nw as f32;
    let sy = h as f32 / nh as f32;
    for y in 0..nh {
        let fy = ((y as f32 + 0.5) * sy - 0.5).max(0.0);
        let y0 = (fy as usize).min(h - 1);
        let y1 = (y0 + 1).min(h - 1);
        let ty = fy - y0 as f32;
        for x in 0..nw {
            let fx = ((x as f32 + 0.5) * sx - 0.5).max(0.0);
            let x0 = (fx as usize).min(w - 1);
            let x1 = (x0 + 1).min(w - 1);
            let tx = fx - x0 as f32;
            let a = src[y0 * w + x0] as f32 * (1.0 - tx) + src[y0 * w + x1] as f32 * tx;
            let b = src[y1 * w + x0] as f32 * (1.0 - tx) + src[y1 * w + x1] as f32 * tx;
            out[y * nw + x] = (a * (1.0 - ty) + b * ty + 0.5) as u8;
        }
    }
    out
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// OpenCV-style detectMultiScale (scale the image, slide the 24x24 window), then group the hits
fn detect(img: &[u8], w: usize, h: usize, scale_factor: f64, min_neighbors: usize, min_size: i32) -> Vec<Rect> {
    let c = &*CASCADE;
    let mut hits = vec![];
    let mut factor = 1.0f64;
    loop {
        let sw = (w as f64 / factor).round() as usize;
        let sh = (h as f64 / factor).round() as usize;
        let win = ((c.win_w as f64 * factor).round() as i32, (c.win_h as f64 * factor).round() as i32);
        if sw < c.win_w as usize + 1 || sh < c.win_h as usize + 1 {
            break;
        }
        if win.0 >= min_size && win.1 >= min_size {
            let small = if factor == 1.0 { img.to_vec() } else { resize(img, w, h, sw, sh) };
            // integral and squared integral images (one extra row/column of zeros)
            let iw = sw + 1;
            let mut sum = vec![0i64; iw * (sh + 1)];
            let mut sq = vec![0f64; iw * (sh + 1)];
            for y in 0..sh {
                let (mut rs, mut rq) = (0i64, 0f64);
                for x in 0..sw {
                    let v = small[y * sw + x] as i64;
                    rs += v;
                    rq += (v * v) as f64;
                    sum[(y + 1) * iw + x + 1] = sum[y * iw + x + 1] + rs;
                    sq[(y + 1) * iw + x + 1] = sq[y * iw + x + 1] + rq;
                }
            }
            let rsum = |x: i32, y: i32, rw: i32, rh: i32| -> i64 {
                let (x, y, rw, rh) = (x as usize, y as usize, rw as usize, rh as usize);
                sum[(y + rh) * iw + x + rw] - sum[y * iw + x + rw] - sum[(y + rh) * iw + x] + sum[y * iw + x]
            };
            let rsq = |x: i32, y: i32, rw: i32, rh: i32| -> f64 {
                let (x, y, rw, rh) = (x as usize, y as usize, rw as usize, rh as usize);
                sq[(y + rh) * iw + x + rw] - sq[y * iw + x + rw] - sq[(y + rh) * iw + x] + sq[y * iw + x]
            };
            let step = if factor > 2.0 { 1 } else { 2 };
            let (nw, nh) = (c.win_w - 2, c.win_h - 2);
            let area = (nw * nh) as f64;
            let max_y = sh as i32 - c.win_h;
            let max_x = sw as i32 - c.win_w;
            let mut y = 0;
            while y <= max_y {
                let mut x = 0;
                while x <= max_x {
                    let s = rsum(x + 1, y + 1, nw, nh) as f64;
                    let q = rsq(x + 1, y + 1, nw, nh);
                    let nf = area * q - s * s;
                    let nf = if nf > 0.0 { nf.sqrt() } else { 1.0 } as f32;
                    let mut pass = true;
                    for st in &c.stages {
                        let mut total = 0f32;
                        for n in &st.nodes {
                            let mut val = 0f32;
                            for &(rx, ry, rw, rh, wt) in &c.features[n.feature].rects {
                                val += wt * rsum(x + rx, y + ry, rw, rh) as f32;
                            }
                            total += if val < n.threshold * nf { n.left } else { n.right };
                        }
                        if total < st.threshold {
                            pass = false;
                            break;
                        }
                    }
                    if pass {
                        hits.push(Rect { x: (x as f64 * factor).round() as i32, y: (y as f64 * factor).round() as i32, w: win.0, h: win.1 });
                    }
                    x += step;
                }
                y += step;
            }
        }
        factor *= scale_factor;
    }
    group_rects(hits, min_neighbors as i32, 0.2)
}

/// OpenCV groupRectangles: merge overlapping hits, keep groups with enough neighbours
fn group_rects(rects: Vec<Rect>, threshold: i32, eps: f64) -> Vec<Rect> {
    let n = rects.len();
    if n == 0 {
        return vec![];
    }
    let similar = |a: &Rect, b: &Rect| {
        let delta = eps * (a.w.min(b.w) + a.h.min(b.h)) as f64 * 0.5;
        ((a.x - b.x).abs() as f64) <= delta
            && ((a.y - b.y).abs() as f64) <= delta
            && ((a.x + a.w - b.x - b.w).abs() as f64) <= delta
            && ((a.y + a.h - b.y - b.h).abs() as f64) <= delta
    };
    // union-find partition
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(p: &mut Vec<usize>, mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for i in 0..n {
        for j in i + 1..n {
            if similar(&rects[i], &rects[j]) {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                if a != b {
                    parent[b] = a;
                }
            }
        }
    }
    let mut groups: std::collections::HashMap<usize, (f64, f64, f64, f64, i32)> = Default::default();
    for i in 0..n {
        let r = root(&mut parent, i);
        let g = groups.entry(r).or_insert((0.0, 0.0, 0.0, 0.0, 0));
        g.0 += rects[i].x as f64;
        g.1 += rects[i].y as f64;
        g.2 += rects[i].w as f64;
        g.3 += rects[i].h as f64;
        g.4 += 1;
    }
    let avg: Vec<(Rect, i32)> = groups
        .values()
        .map(|g| {
            let s = 1.0 / g.4 as f64;
            (Rect { x: (g.0 * s).round() as i32, y: (g.1 * s).round() as i32, w: (g.2 * s).round() as i32, h: (g.3 * s).round() as i32 }, g.4)
        })
        .collect();
    let mut out = vec![];
    for (i, (r1, n1)) in avg.iter().enumerate() {
        if *n1 <= threshold {
            continue;
        }
        let inside = avg.iter().enumerate().any(|(j, (r2, n2))| {
            if i == j || *n2 <= threshold {
                return false;
            }
            let dx = (r2.w as f64 * eps).round() as i32;
            let dy = (r2.h as f64 * eps).round() as i32;
            r1.x >= r2.x - dx && r1.y >= r2.y - dy && r1.x + r1.w <= r2.x + r2.w + dx && r1.y + r1.h <= r2.y + r2.h + dy && (*n2 > 3.max(*n1) || *n1 < 3)
        });
        if !inside {
            out.push(*r1);
        }
    }
    out
}

/// ranges: [[from,to],...] in seconds. aspect = video width/height.
pub async fn track(file: &str, ranges: &[(f64, f64)], aspect: f64, mut on_progress: impl FnMut(f64)) -> Result<Value> {
    Lazy::force(&CASCADE);
    let h = ((W as f64 / aspect / 2.0).round() as usize * 2).max(2);
    let mut out = vec![];
    let total = ranges.iter().map(|(f, t)| t - f).sum::<f64>().max(1e-9);
    let mut done = 0.0;
    for &(from, to) in ranges {
        let frames = media::gray_frames(file, from, to, FPS, W as u32, h as u32, "").await?;
        // detection is CPU work: run it off the async threads
        let res = tokio::task::spawn_blocking(move || {
            let mut list = vec![];
            let mut prev: Option<Vec<u8>> = None;
            let min = ((h as f64) * 0.12).round() as i32;
            for (k, frame) in frames.iter().enumerate() {
                let found = detect(frame, W, h, 1.15, 5, min);
                let mut faces = vec![];
                for r in found {
                    // motion in the mouth area compared with the previous frame
                    let mut talk = 0.0;
                    if let Some(p) = &prev {
                        let x0 = r.x + (r.w as f64 * 0.25).round() as i32;
                        let x1 = r.x + (r.w as f64 * 0.75).round() as i32;
                        let y0 = r.y + (r.h as f64 * 0.65).round() as i32;
                        let y1 = (h as i32).min(r.y + r.h);
                        let (mut s, mut cnt) = (0f64, 0f64);
                        let mut y = y0;
                        while y < y1 {
                            let mut x = x0;
                            while x < x1 {
                                let i = y as usize * W + x as usize;
                                if i < frame.len() {
                                    s += (frame[i] as f64 - p[i] as f64).abs();
                                    cnt += 1.0;
                                }
                                x += 2;
                            }
                            y += 2;
                        }
                        talk = if cnt > 0.0 { s / cnt } else { 0.0 };
                    }
                    faces.push(json!({ "x": (r.x as f64 + r.w as f64 / 2.0) / W as f64, "y": (r.y as f64 + r.h as f64 / 2.0) / h as f64, "w": r.w as f64 / W as f64, "talk": fix(talk, 2) }));
                }
                list.push(json!({ "t": fix(from + k as f64 / FPS, 2), "faces": faces }));
                prev = Some(frame.clone());
            }
            list
        })
        .await?;
        out.extend(res);
        done += to - from;
        on_progress(done / total);
    }
    Ok(Value::Array(out))
}

fn med(a: &[f64]) -> f64 {
    let mut v = a.to_vec();
    v.sort_by(|x, y| x.partial_cmp(y).unwrap());
    v[v.len() / 2]
}

/// camera point for one time range: the face that talks the most, otherwise the largest one
pub fn focus(points: &[Value], from: f64, to: f64) -> Option<Value> {
    let inside: Vec<&Value> = points.iter().filter(|p| p.f("t") >= from - 0.25 && p.f("t") <= to + 0.25 && !p.arr("faces").is_empty()).collect();
    if inside.is_empty() {
        return None;
    }
    struct G {
        x: f64,
        n: f64,
        talk: f64,
        w: f64,
        xs: Vec<f64>,
        ys: Vec<f64>,
    }
    let mut groups: Vec<G> = vec![];
    for p in &inside {
        for f in p.arr("faces") {
            let i = match groups.iter().position(|g| (g.x - f.f("x")).abs() < 0.12) {
                Some(i) => i,
                None => {
                    groups.push(G { x: f.f("x"), n: 0.0, talk: 0.0, w: 0.0, xs: vec![], ys: vec![] });
                    groups.len() - 1
                }
            };
            let g = &mut groups[i];
            g.n += 1.0;
            g.talk += f.f("talk");
            g.w += f.f("w");
            g.xs.push(f.f("x"));
            g.ys.push(f.f("y"));
            g.x = g.xs.iter().sum::<f64>() / g.xs.len() as f64;
        }
    }
    let min = 2f64.max(inside.len() as f64 * 0.25);
    let real_count = groups.iter().filter(|g| g.n >= min).count();
    let mut pool: Vec<&G> = if real_count > 0 { groups.iter().filter(|g| g.n >= min).collect() } else { groups.iter().collect() };
    let score = |g: &G| (g.talk / g.n) * g.n.sqrt();
    pool.sort_by(|a, b| {
        let d = score(b) - score(a);
        if d != 0.0 { d.partial_cmp(&0.0).unwrap() } else { (b.w - a.w).partial_cmp(&0.0).unwrap() }
    });
    let best = pool[0];
    Some(json!({ "x": fix(med(&best.xs), 3), "y": fix(med(&best.ys), 3), "w": fix(best.w / best.n, 3), "people": real_count.max(1) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cascade_loads() {
        let c = &*CASCADE;
        assert_eq!(c.stages.len(), 25);
        assert_eq!(c.features.len(), 2913);
        assert_eq!(c.stages.iter().map(|s| s.nodes.len()).sum::<usize>(), 2913);
    }
}

#[cfg(test)]
mod test_file {
    #[test]
    fn detect_file() {
        let Ok(p) = std::env::var("FACE_GRAY") else { return };
        let b = std::fs::read(p).unwrap();
        let h = b.len() / 320;
        let r = super::detect(&b, 320, h, 1.15, 5, ((h as f64) * 0.12).round() as i32);
        println!("FACES {:?}", r);
    }
}
