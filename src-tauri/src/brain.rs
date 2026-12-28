//! "Edit brain": editing rules computed on this computer (no AI)
use crate::plan::cut_len;
use crate::smart::{motion_frames, FPS};
use crate::util::{fix, V};
use serde_json::{json, Map, Value};

struct Pack {
    every: usize,
    other: &'static str,
    list: &'static [&'static str],
}
fn pack(id: &str) -> Pack {
    match id {
        "santai" => Pack { every: 1, other: "none", list: &["gl:fx_blurcut", "gl:fx_leak", "gl:fx_blurcut", "dissolve"] },
        "sedang" => Pack { every: 1, other: "none", list: &["gl:fx_whip", "gl:fx_blurcut", "gl:fx_punch", "gl:fx_leak"] },
        "cepat" => Pack { every: 1, other: "none", list: &["gl:fx_punch", "gl:fx_flash", "gl:fx_rgb", "gl:fx_whip", "gl:fx_shake", "gl:fx_spin"] },
        "wah" => Pack { every: 1, other: "none", list: &["gl:cube", "gl:doorway", "gl:ripple", "gl:GlitchMemories", "gl:CrossZoom", "gl:swap"] },
        "glitch" => Pack { every: 1, other: "none", list: &["gl:GlitchMemories", "gl:CrossZoom", "gl:GlitchDisplace"] },
        _ => Pack { every: 2, other: "dissolve", list: &["gl:CrossZoom", "gl:doorway", "gl:directional-easing"] },
    }
}

pub fn polish(cuts: &[Value], clips: &[Value], motion: &Map<String, Value>, pack_id: &str, mood: &str) -> Value {
    let style = pack(if pack_id == "auto" { mood } else { pack_id });
    let (mut changes, mut fancy, mut zooms, mut brightened) = (0usize, 0usize, 0usize, 0usize);
    let mut out = vec![];
    for (i, c) in cuts.iter().enumerate() {
        let clip = clips.iter().find(|k| k.s("id") == c.s("clipId"));
        let all = motion.get(&c.s("clipId")).map(motion_frames).unwrap_or_default();
        let a = ((c.f("start") * FPS).round() as usize).min(all.len());
        let b = ((c.f("end") * FPS).round() as usize).min(all.len()).max(a);
        let frames = &all[a..b];
        let mean = |f: &dyn Fn(&[f64; 5]) -> f64| frames.iter().map(f).sum::<f64>() / frames.len().max(1) as f64;
        let mut next = c.clone();
        // lighting: dark indoor footage is lifted, overly bright footage is toned down
        let light = if frames.is_empty() { 120.0 } else { mean(&|f| f[4]) };
        let l = if light < 95.0 { fix((1.0 + (110.0 - light) / 130.0).min(1.5), 2) } else if light > 180.0 { 0.9 } else { 1.0 };
        next["light"] = json!(l);
        if l > 1.0 {
            brightened += 1;
        }
        // motion: only nearly still shots get a slow zoom
        let still = clip.map_or(false, |k| k.b("image")) || (!frames.is_empty() && mean(&|f| f[0].hypot(f[1])) < 0.7);
        next["motion"] = json!(if still {
            zooms += 1;
            if (zooms - 1) % 2 == 1 { "zoomout" } else { "zoomin" }
        } else {
            ""
        });
        // transitions: only on scene changes, with a consistent type
        next["transition"] = json!("none");
        if i > 0 {
            let prev = &cuts[i - 1];
            let scene = prev.s("clipId") != c.s("clipId") || (c.f("start") - prev.f("end")).abs() > 0.5;
            if scene && cut_len(c) >= 1.1 && cut_len(prev) >= 1.1 {
                changes += 1;
                next["transition"] = json!(if changes % style.every == 0 {
                    fancy += 1;
                    style.list[(fancy - 1) % style.list.len()]
                } else {
                    style.other
                });
            }
        }
        out.push(next);
    }
    json!({ "cuts": out, "stats": { "fancy": fancy, "zooms": zooms, "brightened": brightened } })
}
