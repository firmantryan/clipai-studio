//! Export: cuts -> intermediate files (in parallel), then join, mix audio, overlay text & logo, save.
use crate::app::Reporter;
use crate::plan::{cut_len, speed, split_cams, word_times};
use crate::util::*;
use crate::{args, media};
use anyhow::{anyhow, Result};
use futures_util::FutureExt;
use once_cell::sync::Lazy;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;

fn filter_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "cerah" => "eq=brightness=0.06:saturation=1.1",
        "vivid" => "eq=contrast=1.12:saturation=1.4",
        "hangat" => "colorbalance=rm=0.12:bm=-0.12",
        "dingin" => "colorbalance=rm=-0.1:bm=0.14",
        "sinema" => "eq=contrast=1.15:saturation=0.85,colorbalance=rs=-0.08:bs=0.1:rh=0.08:bh=-0.08",
        "hitamputih" => "hue=s=0",
        "vintage" => "curves=preset=vintage",
        "tajam" => "unsharp=5:5:0.9",
        _ => return None,
    })
}
const TRANS_DUR: f64 = 0.4;
const GL_DUR: f64 = 0.7;

fn size_of(aspect: &str) -> (f64, f64) {
    match aspect {
        "16:9" => (1920.0, 1080.0),
        "1:1" => (1080.0, 1080.0),
        "4:5" => (1080.0, 1350.0),
        _ => (1080.0, 1920.0),
    }
}
fn even(n: f64) -> i64 {
    ((n / 2.0).round() * 2.0) as i64
}
fn f3(x: f64) -> String {
    fixs(x, 3)
}

// ---------- subtitles ----------
fn ass_time(t: f64) -> String {
    let cs = (t * 100.0).round() as i64;
    format!("{}:{:02}:{:02}.{:02}", cs / 360000, (cs / 6000) % 60, (cs / 100) % 60, cs % 100)
}
/// ASS uses BGR order
fn ass_color(hex: &str, alpha: &str) -> String {
    let h = if hex.len() >= 7 { hex } else { "#ffffff" };
    format!("&H{alpha}{}{}{}", &h[5..7], &h[3..5], &h[1..3])
}
fn no_stars(t: &str) -> String {
    t.replace('*', "")
}

fn base_style() -> Value {
    json!({ "preset": "", "font": "Arial", "size": 5.8, "color": "#ffffff", "bold": true, "upper": false, "outline": 10, "outlineColor": "#000000", "box": false, "boxColor": "#000000", "glow": false, "highlight": "#ffe135", "anim": "none" })
}

pub fn make_ass(subs: &[Value], w: f64, h: f64, style: &Value) -> String {
    let vertical = h > w;
    let mut s = base_style();
    s["y"] = json!(if vertical { 25 } else { 8 });
    if let Some(o) = style.as_object() {
        for (k, v) in o {
            if !v.is_null() {
                s[k] = v.clone();
            }
        }
    }
    let size = (w.min(h) * s.f("size") / 100.0).round();
    let margin_v = (h * s.f("y") / 100.0).round();
    // wide left/right margins on 9:16 so TikTok's buttons don't cover the text
    let margin_lr = if vertical { (w * 0.13).round() } else { (w * 0.08).round() };
    let shift = (w * s.f("x") / 100.0).round();
    let bx = s.b("box");
    let edge = if bx { (size * 0.2).round() } else { (size * s.f("outline") / 100.0).round() };
    let outline = if bx { ass_color(&s.s("boxColor"), "00") } else { ass_color(&s.s("outlineColor"), "00") };
    let main = ass_color(&s.s("color"), "00");
    let upper = s.b("upper");
    let clean = |t: &str| {
        let x = no_stars(t).replace(['{', '}', '\\'], "").replace('\n', " ");
        if upper { x.to_uppercase() } else { x }
    };
    let line = |a: f64, b: f64, tags: &str, text: &str| format!("Dialogue: 0,{},{},D,,0,0,0,,{tags}{text}", ass_time(a), ass_time(b));
    let glow = if s.b("glow") { "{\\blur6}" } else { "" };
    let anim = s.s("anim");
    let mut events = vec![];
    for sub in subs {
        if anim == "word" || anim == "reveal" {
            let words = word_times(sub);
            for (i, (_, ws, we)) in words.iter().enumerate() {
                let text = words.iter().enumerate().map(|(k, (t, _, _))| {
                    if anim == "reveal" {
                        if k > i { format!("{{\\alpha&HFF&}}{}{{\\alpha&H00&}}", clean(t)) } else { clean(t) }
                    } else if k == i {
                        format!("{{\\1c{}&}}{}{{\\1c{}&}}", ass_color(&s.s("highlight"), "00"), clean(t), main)
                    } else {
                        clean(t)
                    }
                }).collect::<Vec<_>>().join(" ");
                events.push(line(*ws, if i == words.len() - 1 { sub.f("end") } else { *we }, glow, &text));
            }
        } else {
            let tags = match anim.as_str() {
                "pop" => "{\\fscx70\\fscy70\\t(0,140,\\fscx108\\fscy108)\\t(140,220,\\fscx100\\fscy100)}",
                "fade" => "{\\fad(180,140)}",
                _ => "",
            };
            events.push(line(sub.f("start"), sub.f("end"), &format!("{tags}{glow}"), &clean(&sub.s("text"))));
        }
    }
    format!("[Script Info]
ScriptType: v4.00+
PlayResX: {}
PlayResY: {}
WrapStyle: 0

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: D,{},{},{main},{main},{outline},&H80000000,{},0,0,0,100,100,0,0,{},{},{},2,{},{},{},1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
{}
",
        num(w), num(h), s.s("font"), num(size), if s.b("bold") { -1 } else { 0 }, if bx { 3 } else { 1 }, num(edge), if bx || s.b("glow") { 0 } else { 1 },
        num((margin_lr + shift).max(0.0)), num((margin_lr - shift).max(0.0)), num(margin_v), events.join("\n"))
}

fn srt_time(t: f64) -> String {
    let ms = (t * 1000.0).round() as i64;
    format!("{:02}:{:02}:{:02},{:03}", ms / 3600000, (ms / 60000) % 60, (ms / 1000) % 60, ms % 1000)
}
pub fn make_srt(subs: &[Value]) -> String {
    subs.iter().enumerate().map(|(i, s)| format!("{}\n{} --> {}\n{}\n", i + 1, srt_time(s.f("start")), srt_time(s.f("end")), no_stars(&s.s("text")))).collect::<Vec<_>>().join("\n")
}

// ---------- one cut ----------
fn fit_filter(fit: &str, w: i64, h: i64, pre: &str) -> String {
    if fit == "blur" {
        let (bw, bh) = (even(w as f64 / 4.0), even(h as f64 / 4.0));
        return format!("[0:v]{pre},split[a][b];[a]scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh},boxblur=8:2,scale={w}:{h}[bg];[b]scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2");
    }
    format!("[0:v]{pre},scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}")
}

/// auto camera: focus point (x,y 0..1 in the footage) and zoom. The preview uses the same formula.
fn cam_rect(cam: &Value, sw: f64, sh: f64, w: f64, h: f64) -> (i64, i64, i64, i64) {
    let z = if cam.f("z") > 0.0 { cam.f("z") } else { 1.0 };
    let k = (w / sw).max(h / sh) * z;
    let (bw, bh) = (even(sw * k), even(sh * k));
    let x = (cam.f("x") * bw as f64 - w / 2.0).min(bw as f64 - w).max(0.0).round() as i64;
    let y = (cam.f("y") * bh as f64 - h * 0.4).min(bh as f64 - h).max(0.0).round() as i64;
    (bw, bh, x, y)
}

fn bt709() -> Vec<String> {
    args!["-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709"]
}
/// intermediate file: nearly lossless quality, fastest encode (only used temporarily)
fn mid() -> Vec<String> {
    args!["-c:v", "libx264", "-preset", "ultrafast", "-crf", "14"]
}
fn is_gl(cut: &Value) -> bool {
    cut.s("transition").starts_with("gl:")
}

struct Seg<'a> {
    cut: &'a Value,
    clip: &'a Value,
    broll_clip: Option<&'a Value>,
    fit: &'a str,
    w: i64,
    h: i64,
    fps: f64,
    dur: f64,
    frames: i64,
    prev_frame: Option<String>,
    hold: bool,
    out: String,
}

fn segment_args(o: &Seg) -> Vec<String> {
    let (cut, clip) = (o.cut, o.clip);
    let fit = if !cut.s("fit").is_empty() { cut.s("fit") } else { o.fit.to_string() };
    let sp = speed(cut);
    let src_dur = f3(cut.f("end") - cut.f("start"));
    // b-roll: picture from other footage, audio stays from this cut
    let vclip = if !cut["broll"].is_null() { o.broll_clip.unwrap_or(clip) } else { clip };
    let same = std::ptr::eq(vclip, clip);
    let vstart = if same { cut.f("start") } else { cut["broll"].f("start") };
    let mut a: Vec<String> = if vclip.b("image") {
        args!["-loop", "1", "-framerate", num(o.fps), "-t", &src_dur, "-i", vclip.s("path")]
    } else {
        args!["-ss", num(vstart), "-t", &src_dur, "-i", vclip.s("path")]
    };
    let sound = clip.b("hasAudio") && !clip.b("image");
    let extra: Vec<String> = if !same {
        if sound { args!["-ss", num(cut.f("start")), "-t", &src_dur, "-i", clip.s("path")] } else { args!["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"] }
    } else if sound {
        vec![]
    } else {
        args!["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"]
    };
    let a_index = if extra.is_empty() { 0 } else { 1 };
    let pre = format!("{}{}setpts=(PTS-STARTPTS)/{}", if vclip.b("interlaced") { format!("{},", media::DEINT) } else { String::new() }, if !vclip.s("hdr").is_empty() { format!("{},", media::TONEMAP) } else { String::new() }, num(sp));
    let (w, h) = (o.w, o.h);
    let framed = same && !clip.b("image") && fit != "blur" && clip.f("width") > 0.0 && clip.f("height") > 0.0;
    let people = cut.arr("people");
    let mut v = if framed && cut.b("split") && people.len() > 1 && h > w {
        // two people at once: left face on top, right face at the bottom
        let half = h / 2;
        let cams = split_cams(&people, clip.f("width"), clip.f("height"), w as f64, h as f64);
        let part = |c: &Value| {
            let (bw, bh, x, y) = cam_rect(c, clip.f("width"), clip.f("height"), w as f64, half as f64);
            format!("scale={bw}:{bh},crop={w}:{half}:{x}:{y}")
        };
        format!("[0:v]{pre},split[s1][s2];[s1]{}[up];[s2]{}[dn];[up][dn]vstack,drawbox=x=0:y={}:w={w}:h=6:color=white@0.9:t=fill", part(&cams[0]), part(&cams[1]), half - 3)
    } else if framed && cut["cam"].is_object() {
        let (bw, bh, x, y) = cam_rect(&cut["cam"], clip.f("width"), clip.f("height"), w as f64, h as f64);
        format!("[0:v]{pre},scale={bw}:{bh},crop={w}:{h}:{x}:{y}")
    } else {
        fit_filter(&fit, w, h, &pre)
    };
    v += &format!(",fps={},tpad=stop_mode=clone:stop_duration={}", num(o.fps), if same { 1 } else { 4 });
    if let Some(f) = filter_of(&cut.s("filter")) {
        v += &format!(",{f}");
    }
    if cut.f("light") != 0.0 {
        v += &format!(",eq=gamma={}:saturation=1.08:contrast=1.03", num(cut.f("light")));
    }
    let sc = if cut.f("scale") > 0.0 { cut.f("scale") } else { 1.0 };
    if sc != 1.0 || cut.f("x") != 0.0 || cut.f("y") != 0.0 {
        // size & position from the preview: the video is placed on a black background
        let (fw, fh) = (even(w as f64 * sc), even(h as f64 * sc));
        let ox = ((w - fw) as f64 / 2.0 + cut.f("x") * w as f64).round();
        let oy = ((h - fh) as f64 / 2.0 + cut.f("y") * h as f64).round();
        v += &format!(",scale={fw}:{fh}[fg];color=black:s={w}x{h}:r={}[mat];[mat][fg]overlay={}:{}:shortest=1", num(o.fps), num(ox), num(oy));
    }
    let motion = cut.s("motion");
    if motion == "zoomin" || motion == "zoomout" {
        let d = f3(o.dur);
        let k = if o.hold { if motion == "zoomin" { "1.14".to_string() } else { "1".to_string() } } else if motion == "zoomin" { format!("(1+0.14*min(t/{d},1))") } else { format!("(1.14-0.14*min(t/{d},1))") };
        v += &format!(",scale=w='2*trunc({w}*{k}/2)':h='2*trunc({h}*{k}/2)':eval=frame,crop={w}:{h}");
    }
    v += ",setsar=1,format=yuv420p[base]";
    let tr = cut.s("transition");
    let trans = o.prev_frame.is_some() && !tr.is_empty() && tr != "none" && !is_gl(cut);
    let mut prev: Vec<String> = vec![];
    if trans {
        let d = TRANS_DUR.min(o.dur / 2.0);
        let hh = d / 2.0;
        let n = if extra.is_empty() { 1 } else { 2 };
        prev.extend(args!["-loop", "1", "-framerate", num(o.fps), "-t", f3(d), "-i", o.prev_frame.clone().unwrap()]);
        if tr == "fadeblack" || tr == "fadewhite" {
            let color = if tr == "fadeblack" { "black" } else { "white" };
            v += &format!(";[{n}:v]format=yuv420p,fade=t=out:st=0:d={}:color={color}[p];[base]fade=t=in:st={}:d={}:color={color}[b];[b][p]overlay=eof_action=pass:enable='lt(t,{})'[v]", num(hh), num(hh), num(hh), num(hh));
        } else if tr == "dissolve" {
            v += &format!(";[{n}:v]format=yuva420p,fade=t=out:st=0:d={}:alpha=1[p];[base][p]overlay=eof_action=pass,format=yuv420p[v]", num(d));
        } else {
            let pos = match tr.as_str() {
                "slideup" => format!("x=0:y='-h*t/{}'", num(d)),
                "slideright" => format!("x='w*t/{}':y=0", num(d)),
                _ => format!("x='-w*t/{}':y=0", num(d)),
            };
            v += &format!(";[{n}:v]format=yuv420p[p];[base][p]overlay={pos}:eof_action=pass[v]");
        }
    } else {
        v += ";[base]null[v]";
    }
    let fade = 0.03f64.min(o.dur / 4.0);
    let vol = cut.fo("volume").unwrap_or(1.0);
    let au = format!("[{a_index}:a:0]aresample=48000,aformat=channel_layouts=stereo,{}volume={},apad,atrim=0:{},afade=t=in:d={},afade=t=out:st={}:d={}[a]",
        if sound && sp != 1.0 { format!("atempo={},", num(sp)) } else { String::new() }, num(vol), fixs(o.dur, 4), num(fade), f3(o.dur - fade), num(fade));
    a.extend(extra);
    a.extend(prev);
    a.extend(args!["-filter_complex", format!("{v};{au}"), "-map", "[v]", "-map", "[a]", "-frames:v", o.frames.to_string(), "-t", fixs(o.dur, 4)]);
    a.extend(mid());
    a.extend(bt709());
    a.extend(args!["-c:a", "pcm_s16le", &o.out]);
    a
}

// ---------- 3D transitions drawn by the window ----------
static GL_WAIT: Lazy<Mutex<HashMap<u64, tokio::sync::oneshot::Sender<String>>>> = Lazy::new(Default::default);
static GL_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub fn glframe_answer(id: u64, data: Vec<u8>) {
    if let Some(tx) = GL_WAIT.lock().unwrap().remove(&id) {
        let _ = tx.send(String::from_utf8_lossy(&data).to_string());
    }
}
async fn gl_frame(name: &str, a: &str, b: &str, progress: f64) -> Result<Vec<u8>> {
    let id = GL_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let (tx, rx) = tokio::sync::oneshot::channel();
    GL_WAIT.lock().unwrap().insert(id, tx);
    emit("glframe", json!({ "id": id, "args": [name, a, b, progress] }));
    let out = crate::ai::cancellable(async { rx.await.map_err(|_| anyhow!("window closed")) }).await;
    GL_WAIT.lock().unwrap().remove(&id);
    let out = out?;
    if let Some(e) = out.strip_prefix("error:") {
        return Err(anyhow!("{e}"));
    }
    data_url(&out)
}
fn data_url(u: &str) -> Result<Vec<u8>> {
    use base64::Engine;
    let b = u.split_once(',').map(|x| x.1).unwrap_or("");
    Ok(base64::engine::general_purpose::STANDARD.decode(b)?)
}
fn png_url(f: &Path) -> Result<String> {
    use base64::Engine;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(std::fs::read(f)?)))
}

/// 3D/glitch/ripple transitions: the tail of the previous cut (still moving) + the start of this cut are drawn in the window
#[allow(clippy::too_many_arguments)]
async fn apply_gl(cut: &Value, prev_cut: &Value, prev_clip: &Value, prev_broll: Option<&Value>, fit: &str, w: i64, h: i64, fps: f64, dur: f64, tmp: &Path, i: usize) -> Result<String> {
    let n = ((GL_DUR.min(dur / 2.0) * fps).round() as i64).max(2);
    let sp = speed(prev_cut);
    let len = n as f64 / fps * sp;
    let start = if prev_clip.b("image") { 0.0 } else { prev_cut.f("end").min(prev_clip.f("duration") - 0.2).max(0.0) };
    let mut tail_cut = prev_cut.clone();
    tail_cut["start"] = json!(start);
    tail_cut["end"] = json!(start + len);
    tail_cut["transition"] = json!("none");
    if !prev_cut["broll"].is_null() && prev_broll.is_some() {
        // previous cut is b-roll: its tail comes from the b-roll too
        let pb = prev_broll.unwrap();
        let bs = (prev_cut["broll"].f("start") + (prev_cut.f("end") - prev_cut.f("start"))).min(pb.f("duration") - len - 0.05).max(0.0);
        let s2 = prev_cut.f("end").min((prev_clip.f("duration") - len - 0.05).max(0.0));
        tail_cut["start"] = json!(s2);
        tail_cut["end"] = json!(s2 + len);
        let mut br = prev_cut["broll"].clone();
        br["start"] = json!(bs);
        tail_cut["broll"] = br;
    }
    let tail = tmp.join(format!("tail{i}.mkv")).to_string_lossy().to_string();
    let seg = Seg { cut: &tail_cut, clip: prev_clip, broll_clip: prev_broll, fit, w, h, fps, dur: n as f64 / fps, frames: n, prev_frame: None, hold: true, out: tail.clone() };
    media::run(segment_args(&seg)).await?;
    let pat = |p: &str| tmp.join(format!("{p}{i}_%03d.png")).to_string_lossy().to_string();
    media::run(args!["-i", &tail, "-frames:v", n.to_string(), "-start_number", "0", pat("a")]).await?;
    media::run(args!["-i", tmp.join(format!("p{i}.mkv")).to_string_lossy(), "-frames:v", n.to_string(), "-start_number", "0", pat("b")]).await?;
    let f = |p: &str, k: i64| tmp.join(format!("{p}{i}_{k:03}.png"));
    let name = cut.s("transition")[3..].to_string();
    for k in 0..n {
        let bytes = gl_frame(&name, &png_url(&f("a", k))?, &png_url(&f("b", k))?, (k + 1) as f64 / (n + 1) as f64).await?;
        std::fs::write(f("g", k), bytes)?;
    }
    let mut a = args!["-i", tmp.join(format!("p{i}.mkv")).to_string_lossy(), "-framerate", num(fps), "-i", pat("g"), "-filter_complex", "[0:v][1:v]overlay=eof_action=pass,format=yuv420p[v]", "-map", "[v]", "-map", "0:a"];
    a.extend(mid());
    a.extend(args!["-c:a", "copy", tmp.join(format!("p{i}t.mkv")).to_string_lossy()]);
    media::run(a).await?;
    for k in 0..n {
        for p in ["a", "b", "g"] {
            let _ = std::fs::remove_file(f(p, k));
        }
    }
    Ok(format!("p{i}t.mkv"))
}

// ---------- encoders ----------
fn encoder_args(codec: &str, quality: &str, gpu: Option<&str>) -> Vec<String> {
    let q = match quality { "hemat" => 30, "tinggi" => 20, _ => 24 };
    let crf = match quality { "hemat" => 26, "tinggi" => 17, _ => 20 };
    let h265 = codec == "h265";
    if let Some(g) = gpu {
        let name = if h265 { g.replace("h264", "hevc") } else { g.to_string() };
        let tag = if h265 { args!["-tag:v", "hvc1"] } else { vec![] };
        if g.ends_with("nvenc") {
            let mut a = args!["-c:v", name, "-preset", "p4", "-tune", "hq", "-rc", "vbr", "-cq", q.to_string(), "-b:v", "0"];
            a.extend(tag);
            return a;
        }
        if g.ends_with("qsv") {
            let mut a = args!["-c:v", name, "-preset", "faster", "-global_quality", q.to_string()];
            a.extend(tag);
            return a;
        }
        if g.ends_with("amf") {
            let mut a = args!["-c:v", name, "-quality", "balanced", "-rc", "cqp", "-qp_i", q.to_string(), "-qp_p", (q + 2).to_string(), "-qp_b", (q + 4).to_string()];
            a.extend(tag);
            return a;
        }
    }
    if h265 {
        args!["-c:v", "libx265", "-preset", "fast", "-crf", (crf + 3).to_string(), "-tag:v", "hvc1"]
    } else {
        args!["-c:v", "libx264", "-preset", "veryfast", "-crf", crf.to_string()]
    }
}

pub struct Ctx {
    pub tmp: PathBuf,
    pub w: i64,
    pub h: i64,
    pub fps: f64,
    pub parts: Vec<String>,
    pub video_len: f64,
}

/// stage 1: all cuts become intermediate files (in parallel). Can run while the window draws the text.
pub async fn prepare(job: &mut Value, report: Reporter) -> Result<Ctx> {
    let cuts = job.arr("cuts");
    let opts = job["exportOptions"].clone();
    let res = opts.fo("res").unwrap_or(1080.0);
    let fps = opts.fo("fps").unwrap_or(30.0);
    let gpu = opts.get("gpu") != Some(&Value::Bool(false));
    if cuts.is_empty() {
        return Err(anyhow!("{}", tr!("The timeline is empty.")));
    }
    let (bw, bh) = size_of(&job.s("aspect"));
    let (w, h) = (even(bw * res / 1080.0), even(bh * res / 1080.0));
    let fit = if job.s("fit").is_empty() { "crop".to_string() } else { job.s("fit") };
    // details for footage that's missing them (older projects)
    let used: Vec<String> = cuts.iter().flat_map(|x| vec![x.s("clipId"), x["broll"].s("clipId")]).collect();
    let mut clips = job.arr("clips");
    for c in clips.iter_mut() {
        if used.contains(&c.s("id")) && !c.b("image") && (c.get("hdr").is_none() || c.get("vcodec").is_none() || c.get("interlaced").is_none() || (c.f("width") == 0.0 && cuts.iter().any(|x| x.s("clipId") == c.s("id") && x["cam"].is_object()))) {
            let info = media::probe(&c.s("path")).await?;
            if let (Some(o), Some(i)) = (c.as_object_mut(), info.as_object()) {
                for (k, v) in i {
                    o.insert(k.clone(), v.clone());
                }
            }
        }
    }
    job["clips"] = json!(clips);
    let output = job.s("output");
    let canon = |p: &str| std::fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p));
    if clips.iter().any(|c| canon(&c.s("path")) == canon(&output)) {
        return Err(anyhow!("{}", tr!("The output name can't be the same as a footage file.")));
    }
    let tmp = make_temp("potongin-")?;
    let r: Result<Ctx> = async {
        let frames: Vec<i64> = cuts.iter().map(|c| ((cut_len(c) * fps).round() as i64).max(1)).collect();
        let video_len: f64 = frames.iter().map(|n| *n as f64 / fps).sum();
        let limit = (num_cpus::get() / 3).clamp(1, 4);
        let sem = Arc::new(tokio::sync::Semaphore::new(limit));
        let by_id: HashMap<String, Value> = clips.iter().map(|c| (c.s("id"), c.clone())).collect();
        for c in &cuts {
            if !by_id.contains_key(&c.s("clipId")) {
                return Err(anyhow!("{}", tr!("The footage for one of the cuts has been removed.")));
            }
        }
        let by_id = Arc::new(by_id);
        let done = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let total = cuts.len();
        type Job = futures_util::future::Shared<futures_util::future::BoxFuture<'static, Result<(), String>>>;
        let mut jobs: Vec<Job> = vec![];
        for i in 0..cuts.len() {
            let cut = cuts[i].clone();
            let dur = frames[i] as f64 / fps;
            let need_prev = i > 0 && !cut.s("transition").is_empty() && cut.s("transition") != "none" && !is_gl(&cut);
            let prev_job = if need_prev { Some(jobs[i - 1].clone()) } else { None };
            let (sem, by_id, tmp, fit, done, report, nf) = (sem.clone(), by_id.clone(), tmp.clone(), fit.clone(), done.clone(), report.clone(), frames[i]);
            let fut = async move {
                let r: Result<()> = async {
                    let clip = by_id.get(&cut.s("clipId")).unwrap();
                    let broll = by_id.get(&cut["broll"].s("clipId"));
                    // basic transitions use the last frame of the previous cut
                    let mut prev_frame = None;
                    if let Some(p) = prev_job {
                        p.await.map_err(|e| anyhow!("{e}"))?;
                        let pf = tmp.join(format!("last{}.png", i - 1)).to_string_lossy().to_string();
                        let _permit = sem.acquire().await?;
                        media::run(args!["-sseof", "-0.2", "-i", tmp.join(format!("p{}.mkv", i - 1)).to_string_lossy(), "-an", "-update", "1", &pf]).await?;
                        prev_frame = Some(pf);
                    }
                    let seg = Seg { cut: &cut, clip, broll_clip: broll, fit: &fit, w, h, fps, dur, frames: nf, prev_frame, hold: false, out: tmp.join(format!("p{i}.mkv")).to_string_lossy().to_string() };
                    let a = segment_args(&seg);
                    let vclip = if cut["broll"].is_null() { clip } else { broll.unwrap_or(clip) };
                    // graphics card decoding only for heavy videos; retried without it if it fails
                    let heavy = gpu && !vclip.b("image") && (regex::Regex::new("hevc|h265|av1|vp9").unwrap().is_match(&vclip.s("vcodec")) || vclip.f("width") * vclip.f("height") > 2.2e6);
                    let _permit = sem.acquire().await?;
                    if heavy {
                        let mut hw = args!["-hwaccel", "auto"];
                        hw.extend(a.clone());
                        match media::run(hw).await {
                            Ok(_) => {}
                            Err(e) if is_cancel(&e) => return Err(e),
                            Err(_) => {
                                media::run(a).await?;
                            }
                        }
                    } else {
                        media::run(a).await?;
                    }
                    let d = done.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                    report(&tr!("Cutting {0}/{1}: {2}", d, total, clip.s("name")), Some(d as f64 / total as f64));
                    Ok(())
                }
                .await;
                r.map_err(|e| e.to_string())
            };
            jobs.push(fut.boxed().shared());
        }
        let results = futures_util::future::join_all(jobs.iter().cloned()).await;
        if let Some(Err(e)) = results.into_iter().find(|r| r.is_err()) {
            return Err(anyhow!("{e}"));
        }
        // 3D/glitch transitions draw frames through the window, one by one
        let mut names: Vec<String> = (0..cuts.len()).map(|i| format!("p{i}.mkv")).collect();
        for i in 1..cuts.len() {
            if !is_gl(&cuts[i]) {
                continue;
            }
            report(&tr!("Building transition {0}/{1}", i + 1, cuts.len()), Some(0.98));
            let pc = by_id.get(&cuts[i - 1].s("clipId")).unwrap();
            let pb = if cuts[i - 1]["broll"].is_null() { None } else { by_id.get(&cuts[i - 1]["broll"].s("clipId")) };
            names[i] = apply_gl(&cuts[i], &cuts[i - 1], pc, pb, &fit, w, h, fps, frames[i] as f64 / fps, &tmp, i).await?;
        }
        report(&tr!("Cuts ready"), Some(1.0));
        Ok(Ctx { tmp: tmp.clone(), w, h, fps, parts: names.iter().map(|n| format!("file '{n}'")).collect(), video_len })
    }
    .await;
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    r
}

/// stage 2: join, mix audio, overlay text & logo, save
pub async fn finish(ctx: Ctx, job: &Value, report: Reporter) -> Result<Value> {
    let r = finish_in(&ctx, job, report).await;
    let _ = std::fs::remove_dir_all(&ctx.tmp);
    r
}

async fn finish_in(ctx: &Ctx, job: &Value, report: Reporter) -> Result<Value> {
    let output = job.s("output");
    let (vo, music, subs) = (&job["vo"], &job["music"], job.arr("subs"));
    let orig_volume = job.fo("origVolume").unwrap_or(1.0);
    let music_volume = job.fo("musicVolume").unwrap_or(0.12);
    let o = &job["exportOptions"];
    let quality = if o.s("quality").is_empty() { "normal".into() } else { o.s("quality") };
    let codec = if o.s("codec").is_empty() { "h264".into() } else { o.s("codec") };
    let burn = o.get("burn") != Some(&Value::Bool(false));
    let srt = o.b("srt");
    let gpu = o.get("gpu") != Some(&Value::Bool(false));
    let (tmp, w, h, fps) = (&ctx.tmp, ctx.w, ctx.h, ctx.fps);
    let mut parts = ctx.parts.clone();
    let mut video_len = ctx.video_len;
    let logo_path = job["logo"].s("path");
    let logo = (!logo_path.is_empty() && Path::new(&logo_path).exists()).then(|| logo_path.clone());
    let body_len = video_len;
    if logo.is_some() && job["logo"].b("outro") {
        // outro: white screen with the logo, 2.5 seconds
        let mut a = args!["-f", "lavfi", "-i", format!("color=white:s={w}x{h}:r={}:d=2.5", num(fps)), "-i", logo.clone().unwrap(), "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo",
            "-filter_complex", format!("[1:v]scale={}:-2[l];[0:v][l]overlay=(W-w)/2:(H-h)/2,fade=t=in:d=0.4:color=white,format=yuv420p[v]", even(w as f64 * 0.5)),
            "-map", "[v]", "-map", "2:a", "-t", "2.5"];
        a.extend(mid());
        a.extend(args!["-c:a", "pcm_s16le", tmp.join("outro.mkv").to_string_lossy()]);
        media::run(a).await?;
        parts.push("file 'outro.mkv'".into());
        video_len += 2.5;
    }
    std::fs::write(tmp.join("list.txt"), parts.join("\n"))?;
    let has_vo = vo.is_object();
    let has_music = music.is_object();
    let vo_at = vo.f("offset");
    let total = if has_vo { video_len.max(vo_at + vo.f("duration")) } else { video_len };
    let extra = total - video_len;
    let mut inputs = args!["-f", "concat", "-safe", "0", "-i", "list.txt"];
    let clean = job.b("audioPolish");
    let mut filters = vec![format!("[0:a]{}volume={}[a0]", if clean { "highpass=f=80," } else { "" }, num(orig_volume))];
    let mut mix = vec!["[a0]".to_string()];
    let mut n = 1;
    if has_vo {
        inputs.extend(args!["-i", vo.s("path")]);
        let fx = if clean { "highpass=f=80,afftdn=nr=10:nf=-35,acompressor=threshold=0.125:ratio=3:attack=10:release=200,loudnorm=I=-16:TP=-2:LRA=11,aresample=48000," } else { "" };
        let duck = if clean && has_music { format!(",asplit=2[a{n}][vokey]") } else { format!("[a{n}]") };
        filters.push(format!("[{n}:a:0]aresample=48000,aformat=channel_layouts=stereo,{fx}adelay={}:all=1,apad{duck}", (vo_at * 1000.0).round()));
        mix.push(format!("[a{n}]"));
        n += 1;
    }
    if has_music {
        inputs.extend(args!["-stream_loop", "-1", "-i", music.s("path")]);
        filters.push(format!("[{n}:a:0]aresample=48000,aformat=channel_layouts=stereo,volume={},afade=t=out:st={}:d=1.5{}{}[a{n}]", num(music_volume), fixs((total - 1.5).max(0.0), 2),
            if clean { ",afade=t=in:d=0.5" } else { "" }, if clean && has_vo { "[mu];[mu][vokey]sidechaincompress=threshold=0.02:ratio=6:attack=20:release=450" } else { "" }));
        mix.push(format!("[a{n}]"));
        n += 1;
    }
    // auto sound effects (whoosh on transitions, pop on key words, ding on the title)
    let sfx = &job["sfx"];
    if let Some(files) = sfx["files"].as_object() {
        let vol = sfx.fo("vol").unwrap_or(60.0) / 100.0;
        for (kind, file) in files {
            let file = file.as_str().unwrap_or("");
            let times: Vec<f64> = sfx.arr("events").iter().filter(|e| e.s("k") == *kind && e.f("t") >= 0.0 && e.f("t") < total).map(|e| e.f("t")).collect();
            if times.is_empty() || !Path::new(file).exists() {
                continue;
            }
            inputs.extend(args!["-i", file]);
            let outs: Vec<String> = (0..times.len()).map(|j| format!("[sx{n}_{j}]")).collect();
            filters.push(format!("[{n}:a]aresample=48000,aformat=channel_layouts=stereo,volume={}{}", fixs(vol, 2), if times.len() > 1 { format!(",asplit={}{}", times.len(), outs.join("")) } else { outs[0].clone() }));
            for (j, t) in times.iter().enumerate() {
                filters.push(format!("{}adelay={}:all=1[sd{n}_{j}]", outs[j], (t * 1000.0).round()));
                mix.push(format!("[sd{n}_{j}]"));
            }
            n += 1;
        }
    }
    filters.push(format!("{}amix=inputs={}:duration=longest:normalize=0,{}alimiter=limit=0.95:level=false,apad,atrim=0:{}[a]", mix.join(""), mix.len(),
        if clean { format!("atrim=0:{},loudnorm=I=-14:TP=-1.5:LRA=11,aresample=48000,", f3(total)) } else { String::new() }, f3(total)));
    let mut vf: Vec<String> = vec![];
    if extra > 0.05 {
        vf.push(format!("tpad=stop_mode=clone:stop_duration={}", f3(extra)));
    }
    // text & shape layer drawn by the window
    let overlay = job.s("overlayList");
    let has_ov = !overlay.is_empty();
    if has_ov {
        if overlay.ends_with(".txt") {
            inputs.extend(args!["-f", "concat", "-safe", "0"]);
        }
        inputs.extend(args!["-i", &overlay]);
        filters.push(format!("[{n}:v]fps={},scale={w}:{h},format=rgba[txt]", num(fps)));
    }
    // plain text styles (not Dynamic) still use ASS subtitles
    let ass_text = burn && !subs.is_empty() && !(has_ov && job.get("textInOverlay") != Some(&Value::Bool(false)));
    if ass_text {
        std::fs::write(tmp.join("sub.ass"), make_ass(&subs, w as f64, h as f64, &job["subStyle"]))?;
        vf.push("subtitles=sub.ass".into());
    }
    let vfs = if vf.is_empty() { "null".to_string() } else { vf.join(",") };
    filters.push(if has_ov { format!("[0:v]{vfs}[base];[base][txt]overlay=eof_action=pass,format=yuv420p[vt]") } else { format!("[0:v]{vfs}[vt]") });
    // progress bar: a line that moves left to right during the video (not on the outro)
    let pb = &job["pbar"];
    if pb.b("on") {
        let th = if pb.f("tebal") > 0.0 { pb.f("tebal") } else { 12.0 };
        let bh = even(h as f64 * th / 1920.0).max(2);
        let y = if pb.s("pos") == "atas" { 0 } else { h - bh };
        let l = f3(body_len);
        let col = if pb.s("color").is_empty() { "0xffd21f".to_string() } else { pb.s("color").replace('#', "0x") };
        filters.push(format!("[vt]drawbox=x=0:y={y}:w=iw:h={bh}:color=black@0.35:t=fill:enable='lt(t,{l})'[vtb];color=c={col}:s={w}x{bh}:r={}[pbc];[vtb][pbc]overlay=x='-w+w*min(t/{l}\\,1)':y={y}:shortest=1:enable='lt(t,{l})'[vtp]", num(fps)));
    } else {
        filters.push("[vt]null[vtp]".into());
    }
    if let Some(lg) = &logo {
        inputs.extend(args!["-i", lg]);
        let li = n + if has_ov { 1 } else { 0 };
        let until = if job["logo"].b("outro") { format!(":enable='lt(t,{})'", f3(body_len)) } else { String::new() };
        filters.push(format!("[{li}:v]scale={}:-2[lg];[vtp][lg]overlay=(W-w)/2:{}{until},format=yuv420p[v]", even(w as f64 * 0.3), even(h as f64 * if h > w { 0.075 } else { 0.04 })));
    } else {
        filters.push("[vtp]null[v]".into());
    }
    let gpus = if gpu { media::gpu_encoders().await? } else { vec![] };
    let out_abs = std::path::absolute(&output).unwrap_or_else(|_| PathBuf::from(&output));
    let mut encoder = "CPU".to_string();
    let mut list: Vec<Option<String>> = gpus.into_iter().map(Some).collect();
    list.push(None);
    for g in list {
        report(&tr!("Saving video…"), Some(0.0));
        let enc = encoder_args(&codec, &quality, g.as_deref());
        let gpu_text = if g.is_some() { tr!(" (graphics card)") } else { String::new() };
        let mut a = inputs.clone();
        a.extend(args!["-filter_complex", filters.join(";"), "-map", "[v]"]);
        a.extend(enc);
        a.extend(args!["-pix_fmt", "yuv420p"]);
        a.extend(bt709());
        a.extend(args!["-map", "[a]", "-c:a", "aac", "-b:a", "192k", "-t", f3(total), "-movflags", "+faststart", out_abs.to_string_lossy()]);
        let rp = report.clone();
        let label = tr!("Saving video{0}…", gpu_text);
        let mut on_t = move |t: f64| rp(&label, Some((t / total).min(1.0)));
        match media::run_ff_in(&a, false, Some(tmp), Some(&mut on_t)).await {
            Ok(_) => {
                encoder = g.map(|x| x.trim_start_matches("h264_").to_uppercase()).unwrap_or("CPU".into());
                break;
            }
            Err(e) => {
                if is_cancel(&e) || g.is_none() {
                    return Err(e);
                }
            }
        }
    }
    if srt && !subs.is_empty() {
        let s = out_abs.to_string_lossy().to_string();
        let base = match s.rfind('.') { Some(i) if i > s.rfind(['/', '\\']).unwrap_or(0) => s[..i].to_string(), _ => s.clone() };
        std::fs::write(format!("{base}.srt"), format!("\u{feff}{}", make_srt(&subs)))?;
    }
    report(&tr!("Done"), Some(1.0));
    Ok(json!({ "duration": total, "encoder": encoder, "size": std::fs::metadata(&out_abs).map(|m| m.len()).unwrap_or(0) }))
}

/// one-step export (prepare + finish)
pub async fn render(job: &mut Value, report: Reporter) -> Result<Value> {
    let r1 = report.clone();
    let ctx = prepare(job, Arc::new(move |t: &str, p: Option<f64>| r1(t, p.map(|p| p * 0.75)))).await?;
    let r2 = report.clone();
    finish(ctx, job, Arc::new(move |t: &str, p: Option<f64>| r2(t, p.map(|p| 0.75 + p * 0.25)))).await
}

// ---------- text layer from the window: raw RGBA frames straight into ffmpeg (qtrle, with transparency) ----------
struct Overlay {
    dir: PathBuf,
    file: PathBuf,
    child: Option<tokio::process::Child>,
    stdin: Option<tokio::process::ChildStdin>,
    blank: Vec<u8>,
    last: Option<Vec<u8>>,
}
static OVERLAY: Lazy<tokio::sync::Mutex<Option<Overlay>>> = Lazy::new(|| tokio::sync::Mutex::new(None));

pub async fn drop_overlay() {
    let mut g = OVERLAY.lock().await;
    if let Some(mut o) = g.take() {
        drop(o.stdin.take());
        if let Some(mut c) = o.child.take() {
            let _ = c.kill().await;
        }
        let _ = std::fs::remove_dir_all(&o.dir);
    }
}

pub async fn overlay_start(o: &Value) -> Result<()> {
    drop_overlay().await;
    let dir = make_temp("potongin-teks-")?;
    let (w, h, fps) = (o.f("W") as usize, o.f("H") as usize, o.f("fps"));
    let file = dir.join("teks.mov");
    let mut ov = Overlay { dir: dir.clone(), file: file.clone(), child: None, stdin: None, blank: vec![], last: None };
    if w > 0 {
        ov.blank = vec![0u8; w * h * 4];
        let mut c = command(&ffmpeg());
        c.args(args!["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", format!("{w}x{h}"), "-r", num(fps), "-i", "-", "-c:v", "qtrle", file.to_string_lossy()])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        let mut child = c.spawn().map_err(|e| anyhow!("ffmpeg: {e}"))?;
        ov.stdin = child.stdin.take();
        ov.child = Some(child);
    }
    *OVERLAY.lock().await = Some(ov);
    Ok(())
}

pub fn overlay_dir() -> Option<PathBuf> {
    OVERLAY.try_lock().ok().and_then(|g| g.as_ref().map(|o| o.dir.clone()))
}

async fn ov_write(buf: Option<Vec<u8>>, count: usize) -> Result<()> {
    let mut g = OVERLAY.lock().await;
    let o = g.as_mut().ok_or_else(|| anyhow!("{}", tr!("Export hasn't started.")))?;
    let data = match buf {
        Some(b) => {
            o.last = Some(b.clone());
            b
        }
        None => o.last.clone().unwrap_or_else(|| o.blank.clone()),
    };
    let stdin = o.stdin.as_mut().ok_or_else(|| anyhow!("{}", tr!("Couldn't save the text layer. ")))?;
    for _ in 0..count.max(1) {
        stdin.write_all(&data).await.map_err(|e| anyhow!("{}{e}", tr!("Couldn't save the text layer. ")))?;
    }
    Ok(())
}

/// data None or empty = a blank (transparent) frame
pub async fn overlay_raw(data: Option<Vec<u8>>, count: f64) -> Result<()> {
    let n = count.round().max(1.0) as usize;
    match data {
        Some(d) if !d.is_empty() => ov_write(Some(d), n).await,
        _ => {
            let blank = OVERLAY.lock().await.as_ref().map(|o| o.blank.clone()).unwrap_or_default();
            ov_write(Some(blank), n).await
        }
    }
}
pub async fn overlay_repeat(count: f64) -> Result<()> {
    ov_write(None, count.round().max(1.0) as usize).await
}
pub async fn overlay_done() -> Result<String> {
    let (child, stdin, file) = {
        let mut g = OVERLAY.lock().await;
        let o = g.as_mut().ok_or_else(|| anyhow!("{}", tr!("Export hasn't started.")))?;
        (o.child.take(), o.stdin.take(), o.file.clone())
    };
    drop(stdin);
    let Some(child) = child else { return Ok(file.to_string_lossy().to_string()) };
    let out = child.wait_with_output().await?;
    if !out.status.success() {
        return Err(anyhow!("{}{}", tr!("Couldn't save the text layer. "), tail(&String::from_utf8_lossy(&out.stderr), 500)));
    }
    Ok(file.to_string_lossy().to_string())
}
/// older path: one PNG per changed frame + an ffconcat list
pub async fn overlay_frame(i: i64, data_url_s: &str) -> Result<()> {
    let dir = OVERLAY.lock().await.as_ref().map(|o| o.dir.clone()).ok_or_else(|| anyhow!("{}", tr!("Export hasn't started.")))?;
    std::fs::write(dir.join(format!("{i}.png")), data_url(data_url_s)?)?;
    Ok(())
}
pub async fn overlay_finish(timeline: &[Value]) -> Result<String> {
    let dir = OVERLAY.lock().await.as_ref().map(|o| o.dir.clone()).ok_or_else(|| anyhow!("{}", tr!("Export hasn't started.")))?;
    let mut lines = vec!["ffconcat version 1.0".to_string()];
    for t in timeline {
        let a = t.as_array().cloned().unwrap_or_default();
        let (i, d) = (a.first().and_then(|v| v.as_f64()).unwrap_or(0.0), a.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0));
        lines.push(format!("file '{}.png'", i as i64));
        lines.push(format!("duration {}", fixs(d, 5)));
    }
    if let Some(last) = timeline.last() {
        lines.push(format!("file '{}.png'", last[0].as_f64().unwrap_or(0.0) as i64));
    }
    let list = dir.join("list.txt");
    std::fs::write(&list, lines.join("\n"))?;
    Ok(list.to_string_lossy().to_string())
}
