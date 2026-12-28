//! Routes each window request (`api.call(name, ...args)`) to its handler. Same names as ClipAI 1.x.
use crate::app::{self, get_settings, src_of, status_reporter, Reporter};
use crate::podcast::{self, Sen, Word};
use crate::util::*;
use crate::{ai, alat, brain, face, lokal, media, plan, render, smart, speaker, transcribe};
use anyhow::{anyhow, Result};
use once_cell::sync::Lazy;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn arg(a: &[Value], i: usize) -> Value {
    a.get(i).cloned().unwrap_or(Value::Null)
}
fn sarg(a: &[Value], i: usize) -> String {
    match a.get(i) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}
fn or<'a>(v: &'a str, d: &'a str) -> &'a str {
    if v.is_empty() { d } else { v }
}
fn status(t: &str) {
    send(t, None, None)
}

pub async fn dispatch(name: &str, a: Vec<Value>) -> Result<Value> {
    Ok(match name {
        "start" => {
            reset_cancel();
            Value::Null
        }
        "cancel" => {
            cancel_all();
            Value::Null
        }
        "pick" => pick(&sarg(&a, 0)).await,
        "pickDir" => pick_dir().await,
        "import" => app::import_media(&sarg(&a, 0), &sarg(&a, 1), None).await?,
        "expandPaths" => app::expand_paths(arg(&a, 0).as_array().map(|v| v.as_slice()).unwrap_or(&[])),
        "plan" => build_plan(arg(&a, 0)).await?,
        "montage" => montage(arg(&a, 0)).await?,
        "silencecut" => {
            let clips = arg(&a, 0).as_array().cloned().unwrap_or_default();
            if clips.is_empty() {
                return Err(anyhow!("{}", tr!("Add some footage first.")));
            }
            let cuts = plan::cuts_without_silence(&clips, &silence_map(&clips).await?, 0.12);
            if cuts.is_empty() {
                return Err(anyhow!("{}", tr!("All footage was detected as silent.")));
            }
            json!({ "cuts": cuts, "subs": [], "title": "", "explanation": tr!("Silent parts removed, {0} cuts left.", cuts.len()) })
        }
        "mood" => {
            let m = arg(&a, 0);
            mood_of(&m).await?
        }
        "polish" => {
            let o = arg(&a, 0);
            let (cuts, clips, pack, music) = (o.arr("cuts"), o.arr("clips"), o.s("pack"), &o["music"]);
            let m = if pack == "auto" && music.is_object() { Some(mood_of(music).await?) } else { None };
            let mut res = brain::polish(&cuts, &clips, &motion_map(&clips).await?, or(&pack, "klinik"), m.as_ref().map(|x| x.s("mood")).as_deref().map(|s| or(s, "sedang")).unwrap_or("sedang"));
            res["mood"] = m.unwrap_or(Value::Null);
            res
        }
        "beatcut" => {
            let o = arg(&a, 0);
            json!(on_beat(o.arr("cuts"), &o.arr("clips"), &o["music"]).await?)
        }
        // ---------- tools ----------
        "gpu:status" => json!({ "card": alat::nvidia().await, "installed": alat::gpu_status() }),
        "gpu:install" => alat::install_gpu(status_reporter()).await?,
        "gpu:remove" => {
            alat::remove_gpu();
            Value::Null
        }
        "yt:dir" => json!(videos_dir().join("ClipAI").join("YouTube").to_string_lossy()),
        "yt:info" => alat::yt_info(sarg(&a, 0).trim(), status_reporter()).await?,
        "yt:download" => {
            let job = Job::default();
            json!(alat::yt_download(&arg(&a, 0), status_reporter(), &job).await?.to_string_lossy())
        }
        "yt:update" => json!(alat::yt_update().await?),
        "app:version" => json!(APP.get().map(|h| h.package_info().version.to_string()).unwrap_or_default()),
        "lang:set" => {
            app::lang_set(&sarg(&a, 0))?;
            Value::Null
        }
        // ---------- background downloads ----------
        "import:bg" => import_bg(&sarg(&a, 0), &sarg(&a, 1)).await?,
        "dl:list" => {
            let list: Vec<Value> = dl_list().lock().unwrap().clone();
            json!(list.iter().map(|d| {
                let mut x = d.clone();
                x["exists"] = json!(!d.s("file").is_empty() && Path::new(&d.s("file")).exists());
                x
            }).collect::<Vec<_>>())
        }
        "dl:start" => {
            let mut d = json!({ "id": format!("d{}", radix36(now_ms() as u64)), "created": now_ms(), "imported": false });
            if let Some(o) = arg(&a, 0).as_object() {
                for (k, v) in o {
                    d[k] = v.clone();
                }
            }
            dl_list().lock().unwrap().insert(0, d.clone());
            tokio::spawn(dl_run(d.s("id")));
            d
        }
        "dl:cancel" => {
            if let Some(j) = DL_JOBS.lock().unwrap().get(&sarg(&a, 0)) {
                j.kill();
            }
            Value::Null
        }
        "dl:retry" => {
            let id = sarg(&a, 0);
            let d = dl_list().lock().unwrap().iter().find(|x| x.s("id") == id).cloned();
            if d.is_some() && !DL_JOBS.lock().unwrap().contains_key(&id) {
                tokio::spawn(dl_run(id));
            }
            d.unwrap_or(Value::Null)
        }
        "dl:mark" => {
            let id = sarg(&a, 0);
            if let Some(d) = dl_list().lock().unwrap().iter_mut().find(|x| x.s("id") == id) {
                d["imported"] = json!(true);
            }
            dl_save();
            Value::Null
        }
        "dl:remove" => {
            let id = sarg(&a, 0);
            let with_file = arg(&a, 1).as_bool().unwrap_or(false);
            if let Some(j) = DL_JOBS.lock().unwrap().get(&id) {
                j.kill();
            }
            let list = dl_list();
            let mut l = list.lock().unwrap();
            if let Some(i) = l.iter().position(|x| x.s("id") == id) {
                if with_file && !l[i].s("file").is_empty() {
                    let _ = std::fs::remove_file(l[i].s("file"));
                }
                l.remove(i);
            }
            drop(l);
            dl_save();
            Value::Null
        }
        "openLink" => {
            let u = match sarg(&a, 0).as_str() {
                "ytdlp" => "https://github.com/yt-dlp/yt-dlp",
                "deno" => "https://github.com/denoland/deno",
                "whisper" => "https://github.com/ggml-org/whisper.cpp",
                "ffmpeg" => "https://ffmpeg.org",
                "sherpa" => "https://github.com/k2-fsa/sherpa-onnx",
                "opencv" => "https://opencv.org",
                _ => "",
            };
            if !u.is_empty() {
                app::open_url(u);
            }
            Value::Null
        }
        "openUrl" => {
            let u = sarg(&a, 0);
            if u.starts_with("https://") || u.starts_with("http://") {
                app::open_url(&u);
            }
            Value::Null
        }
        // ---------- long video -> short clips ----------
        "transcribe" => {
            let o = arg(&a, 0);
            words_of(&o["clip"], or(&o.s("model"), "seimbang"), or(&o.s("lang"), "auto")).await?.0
        }
        "podcast:analyze" => podcast_analyze(arg(&a, 0)).await?,
        "podcast:build" => podcast_build(arg(&a, 0)).await?,
        "hasil:get" => read_json(&data_dir().join("hasil-klip.json")).unwrap_or(Value::Null),
        "hasil:put" => {
            write_json(&data_dir().join("hasil-klip.json"), &arg(&a, 0))?;
            Value::Null
        }
        "proj:list" => app::proj_list(),
        "proj:get" => read_json(&app::proj_path(&sarg(&a, 0))).unwrap_or(Value::Null),
        "proj:put" => {
            let r = arg(&a, 0);
            write_json(&app::proj_path(&r.s("id")), &r)?;
            Value::Null
        }
        "proj:delete" => {
            let _ = std::fs::remove_file(app::proj_path(&sarg(&a, 0)));
            Value::Null
        }
        "logo:read" => app::logo_read(&sarg(&a, 0))?,
        // ---------- export ----------
        "overlay:start" => {
            render::overlay_start(&arg(&a, 0)).await?;
            Value::Null
        }
        "overlay:raw" => {
            render::overlay_raw(None, arg(&a, 1).as_f64().unwrap_or(1.0)).await?;
            Value::Null
        }
        "overlay:repeat" => {
            render::overlay_repeat(arg(&a, 0).as_f64().unwrap_or(1.0)).await?;
            Value::Null
        }
        "overlay:done" => json!(render::overlay_done().await?),
        "overlay:frame" => {
            render::overlay_frame(arg(&a, 0).as_f64().unwrap_or(0.0) as i64, &sarg(&a, 1)).await?;
            Value::Null
        }
        "overlay:finish" => json!(render::overlay_finish(arg(&a, 0).as_array().map(|v| v.as_slice()).unwrap_or(&[])).await?),
        "export" => export_once(arg(&a, 0)).await?,
        "export:begin" => export_begin(arg(&a, 0)).await?,
        "export:end" => export_end(arg(&a, 0)).await?,
        "export:abort" => {
            let p = PENDING.lock().unwrap().take();
            if let Some(p) = p {
                if let Ok(Ok(c)) = p.ctx.await {
                    let _ = std::fs::remove_dir_all(c.tmp);
                }
            }
            render::drop_overlay().await;
            Value::Null
        }
        "export:dir" => json!(videos_dir().join("ClipAI").to_string_lossy()),
        "export:gpu" => json!(media::gpu_encoders().await.unwrap_or_default().iter().map(|g| g.trim_start_matches("h264_").to_string()).collect::<Vec<_>>()),
        "fileUrl" => json!(file_url(Path::new(&sarg(&a, 0)))),
        "sfx:files" => app::sfx_files().await?,
        "frameAt" => app::frame_at(&sarg(&a, 0), arg(&a, 1).as_f64().unwrap_or(0.0)).await?,
        "saveImage" => app::save_image(&sarg(&a, 0), &sarg(&a, 1))?,
        "openTikTok" => {
            app::open_url("https://www.tiktok.com/tiktokstudio/upload");
            Value::Null
        }
        "preview:make" => {
            let dl = sarg(&a, 2);
            let rep = if dl.is_empty() { status_reporter() } else { dl_reporter(dl) };
            app::preview_make(arg(&a, 0), &sarg(&a, 1), rep).await?
        }
        "reveal" => {
            app::reveal(&sarg(&a, 0));
            Value::Null
        }
        "writeText" => {
            std::fs::write(sarg(&a, 0), sarg(&a, 1))?;
            Value::Null
        }
        "brand:get" => read_json(&data_dir().join("merek.json")).unwrap_or(Value::Null),
        "brand:save" => {
            write_json(&data_dir().join("merek.json"), &arg(&a, 0))?;
            Value::Null
        }
        "openKeyPage" => {
            app::open_url(if sarg(&a, 0) == "dattio" { "https://dattioai.com/akun" } else { "https://aistudio.google.com/apikey" });
            Value::Null
        }
        "settings:get" => app::settings_get(),
        "settings:save" => {
            app::settings_save(&arg(&a, 0))?;
            Value::Null
        }
        "models" => {
            let s = get_settings();
            if sarg(&a, 0) == "dattio" { ai::list_models(&s.dattio).await? } else { ai::gemini_models(&s.gemini_key).await? }
        }
        "testDattio" => {
            let s = get_settings();
            ai::chat(&s.dattio, json!(tr!("Reply with one word: ready")), &ai::no_status, None).await?;
            let (b64, expected) = media::color_test().await?;
            json!({ "sees": ai::can_see(&s.dattio, &b64, &expected).await? })
        }
        "project:load" => read_json(&data_dir().join("project.json")).unwrap_or(Value::Null),
        "project:save" => {
            write_json(&data_dir().join("project.json"), &arg(&a, 0))?;
            Value::Null
        }
        "cache:clear" => {
            let _ = std::fs::remove_dir_all(data_dir().join("cache"));
            Value::Null
        }
        _ => return Err(anyhow!("Unknown request: {name}")),
    })
}

fn radix36(mut n: u64) -> String {
    let d = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut s = vec![];
    while n > 0 {
        s.push(d[(n % 36) as usize]);
        n /= 36;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

// ---------- file dialogs ----------
async fn pick(kind: &str) -> Value {
    use tauri_plugin_dialog::DialogExt;
    // automated UI tests: answer the file dialog without a person
    if let Ok(v) = std::env::var("CLIPAI_TEST_PICK") {
        return serde_json::from_str(&v).unwrap_or(json!([]));
    }
    let Some(h) = APP.get() else { return json!([]) };
    let (name, ext): (String, Vec<&str>) = match kind {
        "logo" => (tr!("Logo (transparent PNG)"), vec!["png", "jpg", "jpeg", "webp"]),
        "audio" => ("Audio".into(), vec!["mp3", "wav", "m4a", "aac", "ogg", "flac", "mp4"]),
        _ => (tr!("Videos & photos"), vec!["mp4", "mov", "mkv", "avi", "webm", "m4v", "3gp", "mts", "m2ts", "m2t", "ts", "mpg", "mpeg", "wmv", "flv", "jpg", "jpeg", "png", "webp", "bmp"]),
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    let d = h.dialog().file().add_filter(name, &ext);
    if kind == "video" {
        d.pick_files(move |f| {
            let _ = tx.send(f.unwrap_or_default().into_iter().filter_map(|p| p.into_path().ok()).collect::<Vec<_>>());
        });
    } else {
        d.pick_file(move |f| {
            let _ = tx.send(f.and_then(|p| p.into_path().ok()).into_iter().collect::<Vec<_>>());
        });
    }
    json!(rx.await.unwrap_or_default().iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>())
}
async fn pick_dir() -> Value {
    use tauri_plugin_dialog::DialogExt;
    if let Ok(v) = std::env::var("CLIPAI_TEST_DIR") {
        return json!(v);
    }
    let Some(h) = APP.get() else { return Value::Null };
    let (tx, rx) = tokio::sync::oneshot::channel();
    h.dialog().file().pick_folder(move |f| {
        let _ = tx.send(f.and_then(|p| p.into_path().ok()));
    });
    rx.await.ok().flatten().map(|p| json!(p.to_string_lossy())).unwrap_or(Value::Null)
}
async fn save_dialog(default: &str, ext: &str) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    let h = APP.get()?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    h.dialog().file().set_file_name(default).add_filter(ext.to_uppercase(), &[ext]).save_file(move |f| {
        let _ = tx.send(f.and_then(|p| p.into_path().ok()));
    });
    rx.await.ok().flatten()
}

// ---------- analysis helpers ----------
async fn silence_map(clips: &[Value]) -> Result<plan::SilenceMap> {
    let mut out = plan::SilenceMap::new();
    for (i, c) in clips.iter().enumerate() {
        send(&tr!("Detecting pauses {0}/{1}…", i + 1, clips.len()), Some(i as f64 / clips.len() as f64), None);
        let dur = c.f("duration");
        let list = if c.b("hasAudio") {
            let proxy = c.s("proxy");
            let v = cached(&format!("{}.sil.json", c.s("hash")), || async move {
                // Infinity can't be stored in JSON, so it's capped at the clip duration
                Ok(json!(media::silences(&proxy, -32.0, 0.45).await?.into_iter().map(|(a, b)| json!([a, b.min(dur)])).collect::<Vec<_>>()))
            })
            .await?;
            pairs(&v)
        } else {
            vec![]
        };
        out.insert(c.s("id"), list);
    }
    Ok(out)
}
fn pairs(v: &Value) -> Vec<(f64, f64)> {
    v.as_array().cloned().unwrap_or_default().iter().map(|p| (p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0))).collect()
}

/// whether the DattioAI model can read images (tested once per model)
async fn dattio_sees(cfg: &app::Dattio) -> Result<bool> {
    let f = format!("vision-{}-{}.json", slug(&cfg.model), &sha1_hex(&cfg.base)[..6]);
    let c2 = cfg.clone();
    let v = cached(&f, || async move {
        status(&tr!("Testing whether {0} can see images…", c2.model));
        let (b64, exp) = media::color_test().await?;
        Ok(json!({ "ok": ai::can_see(&c2, &b64, &exp).await? }))
    })
    .await?;
    Ok(v.b("ok"))
}

/// each footage's motion is analyzed once and saved
async fn motion_map(clips: &[Value]) -> Result<Map<String, Value>> {
    let mut out = Map::new();
    for (i, c) in clips.iter().enumerate() {
        if c.b("image") {
            out.insert(c.s("id"), json!([]));
            continue;
        }
        let (proxy, name, n) = (c.s("proxy"), c.s("name"), clips.len());
        let v = cached(&format!("{}.motion.json", c.s("hash")), || async move {
            send(&tr!("Scoring motion {0}/{1}: {2}", i + 1, n, name), Some(i as f64 / n as f64), None);
            smart::analyze_motion(&proxy).await
        })
        .await?;
        out.insert(c.s("id"), v);
    }
    Ok(out)
}

async fn on_beat(cuts: Vec<Value>, clips: &[Value], music: &Value) -> Result<Vec<Value>> {
    status(&tr!("Finding the music beat…"));
    let proxy = music.s("proxy");
    let list = cached(&format!("{}.beats.json", music.s("hash")), || async move { smart::beats(&proxy).await }).await?;
    let list: Vec<f64> = list.as_array().cloned().unwrap_or_default().iter().filter_map(|v| v.as_f64()).collect();
    if list.len() < 4 {
        return Err(anyhow!("{}", tr!("No music beat detected. Try music with a clear beat.")));
    }
    Ok(smart::snap_to_beats(cuts, &list, clips, music.f("duration")))
}

async fn mood_of(music: &Value) -> Result<Value> {
    let f = if music.s("proxy").is_empty() { music.s("path") } else { music.s("proxy") };
    cached(&format!("{}.mood.json", music.s("hash")), || async move { smart::mood(&f).await }).await
}

fn st() -> &'static (dyn Fn(&str) + Send + Sync) {
    &status
}

async fn build_plan(o: Value) -> Result<Value> {
    let set = get_settings();
    let clips = o.arr("clips");
    let (vo, music) = (&o["vo"], &o["music"]);
    let vo_script = o.s("voScript");
    let brief = o.s("brief");
    let use_dattio = set.planner == "dattio";
    if use_dattio && set.dattio.key.is_empty() {
        return Err(anyhow!("{}", tr!("No DattioAI API key yet (Settings button).")));
    }
    if !use_dattio && set.gemini_key.is_empty() {
        return Err(anyhow!("{}", tr!("No Gemini API key yet (Settings button).")));
    }
    if clips.is_empty() {
        return Err(anyhow!("{}", tr!("Add some footage first.")));
    }
    if brief.trim().is_empty() {
        return Err(anyhow!("{}", tr!("First describe what you want this video to be.")));
    }
    // check first before tokens are spent watching footage
    if vo.is_object() && vo_script.trim().is_empty() && set.gemini_key.is_empty() {
        return Err(anyhow!("{}", tr!("DattioAI can't listen to audio. Paste the VO script in the Audio tab, or add a Gemini API key too.")));
    }
    let silence = silence_map(&clips).await?;
    // Gemini is used to watch & listen when its key is set
    let watcher = if !set.gemini_key.is_empty() { "gemini" } else if dattio_sees(&set.dattio).await? { "frames" } else { "none" };
    if watcher == "none" && !clips.iter().any(|c| !c.s("note").trim().is_empty()) {
        return Err(anyhow!("{}", tr!("Model {0} can't see video. Either choose another model in Settings, add a Gemini API key to watch the footage, or write a description under each footage (Media tab).", set.dattio.model)));
    }
    let mut analyses = Map::new();
    for (i, c) in clips.iter().enumerate() {
        let note = format!("{}", tr!("AI watching {0}/{1}: {2}", i + 1, clips.len(), c.s("name")));
        let p = i as f64 / clips.len() as f64;
        let (proxy, dur) = (c.s("proxy"), c.f("duration"));
        if watcher == "gemini" {
            let (k, m) = (set.gemini_key.clone(), set.model.clone());
            let v = cached(&format!("{}.ai.json", c.s("hash")), || async move {
                send(&note, Some(p), None);
                ai::analyze_clip(&k, &m, &proxy, dur, st()).await
            })
            .await?;
            analyses.insert(c.s("id"), v);
        } else {
            let mut seen = if watcher == "frames" {
                let d = set.dattio.clone();
                cached(&format!("{}.eyes-{}.json", c.s("hash"), slug(&set.dattio.model)), || async move {
                    send(&note, Some(p), None);
                    let frames = media::frames(&proxy, dur).await?;
                    ai::analyze_frames(&d, &frames, dur, st()).await
                })
                .await?
            } else {
                json!({})
            };
            let spans = if c.b("hasAudio") { plan::speech_spans(silence.get(&c.s("id")).map(|v| v.as_slice()).unwrap_or(&[]), dur) } else { vec![] };
            seen["speechSpans"] = json!(spans.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>());
            analyses.insert(c.s("id"), seen);
        }
    }
    let mut vo_data = Value::Null;
    if vo.is_object() {
        if !vo_script.trim().is_empty() {
            let (proxy, dur) = (vo.s("proxy"), vo.f("duration"));
            let sil = cached(&format!("{}.sil.json", vo.s("hash")), || async move {
                Ok(json!(media::silences(&proxy, -32.0, 0.25).await?.into_iter().map(|(a, b)| json!([a, b.min(dur)])).collect::<Vec<_>>()))
            })
            .await?;
            vo_data = json!({ "segments": plan::script_to_subs(&vo_script, &plan::speech_spans(&pairs(&sil), dur), dur) });
        } else {
            status(&tr!("AI listening to the voice-over…"));
            let (k, m, proxy, dur) = (set.gemini_key.clone(), set.model.clone(), vo.s("proxy"), vo.f("duration"));
            vo_data = cached(&format!("{}.vo.json", vo.s("hash")), || async move { ai::transcribe_vo(&k, &m, &proxy, dur, st()).await }).await?;
        }
    }
    let current = &o["current"];
    status(&if current.is_array() { tr!("AI revising the edit…") } else { tr!("AI arranging the cuts…") });
    let fit_vo = o.b("fitVo");
    let target = if vo.is_object() && fit_vo { vo.f("duration") } else { o.f("targetSec") };
    let input = json!({ "brief": brief, "clips": clips, "analyses": analyses, "vo": vo_data, "target": target, "current": current, "revision": o["revision"] });
    let res = if use_dattio { ai::parse_json(&ai::chat(&set.dattio, json!(ai::plan_prompt(&input)), st(), None).await?)? } else { ai::make_plan(&set.gemini_key, &set.model, &input, st()).await? };
    let mut cuts = plan::normalize_cuts(&res["cuts"], &clips);
    if cuts.is_empty() {
        return Err(anyhow!("{}", tr!("The AI didn't produce valid cuts. Make your request clearer and try again.")));
    }
    cuts = plan::snap_to_silence(cuts, &silence, &clips, 0.8);
    cuts = plan::carry_extras(cuts, &current.as_array().cloned().unwrap_or_default());
    if vo.is_object() && fit_vo {
        cuts = plan::fit_duration(&cuts, vo.f("duration"), &clips);
    }
    if o.b("smartPick") && !current.is_array() {
        let has_vo = vo.is_object();
        let talking = |c: &Value| !has_vo && analyses.get(&c.s("clipId")).map(|a| a.arr("segments")).unwrap_or_default().iter().any(|s| !s.s("speech").is_empty() && plan::to_sec(&s["start"]) < c.f("end") && plan::to_sec(&s["end"]) > c.f("start"));
        let mm = motion_map(&clips).await?;
        cuts = smart::refine(cuts, &clips, &mm, &talking);
        if music.is_object() && !cuts.iter().any(|c| talking(c)) {
            cuts = on_beat(cuts, &clips, music).await?;
        }
    }
    let subs = if vo_data.is_object() {
        let vd = vo.f("duration");
        let list: Vec<Value> = vo_data.arr("segments").iter().map(|s| json!({ "start": plan::to_sec(&s["start"]), "end": plan::to_sec(&s["end"]).min(vd), "text": s.s("text") })).filter(|s| s.f("end") > s.f("start") && !s.s("text").is_empty()).collect();
        plan::chunk_subs(&list)
    } else {
        plan::subtitles_from_cuts(&cuts, &analyses)
    };
    Ok(json!({ "cuts": cuts, "subs": subs, "title": res.s("title"), "explanation": res.s("explanation") }))
}

async fn montage(o: Value) -> Result<Value> {
    let clips = o.arr("clips");
    let (vo, music) = (&o["vo"], &o["music"]);
    if clips.is_empty() {
        return Err(anyhow!("{}", tr!("Add some footage first.")));
    }
    let goal = if vo.is_object() { vo.f("duration") } else if o.f("target") > 0.0 { o.f("target") } else if music.is_object() { 30f64.min(music.f("duration")) } else { 30.0 };
    let mut cuts = smart::montage(&clips, &motion_map(&clips).await?, goal, 2.5);
    if cuts.is_empty() {
        return Err(anyhow!("{}", tr!("The footage is too short for a montage.")));
    }
    if music.is_object() {
        cuts = on_beat(cuts, &clips, music).await?;
    }
    if vo.is_object() {
        cuts = plan::fit_duration(&cuts, vo.f("duration"), &clips);
    }
    let extra = if music.is_object() { tr!(", cut on the beat") } else { String::new() };
    Ok(json!({ "cuts": cuts, "subs": [], "title": "", "explanation": tr!("{0} best moments picked by motion, sharpness, and light{1}. Each cut shows its \"score\".", cuts.len(), extra) }))
}

// ---------- long video -> short clips ----------
fn speaker_dir() -> PathBuf {
    res_dir().join("speaker")
}
fn whisper_dir() -> PathBuf {
    res_dir().join("whisper")
}
/// words of a clip (cached), plus how long listening took: (words, seconds, engine)
async fn words_of(clip: &Value, model: &str, lang: &str) -> Result<(Value, f64, String)> {
    // old results (from before the language option) are still used for 'auto'
    let tag = if lang.is_empty() || lang == "auto" || lang == "id" { String::new() } else { format!("{lang}.") };
    let name = format!("{}.{model}.{tag}words.json", clip.s("hash"));
    if let Some(v) = read_json(&cache_dir().join(&name)) {
        if v.is_array() {
            return Ok((v, 0.0, "cache".into()));
        }
    }
    let tmp = make_temp("clipai-stt-")?;
    let r = transcribe::transcribe(&clip.s("path"), model, lang, &data_dir().join("model-suara"), &whisper_dir(), &alat::gpu_dir(), &tmp, status_reporter()).await;
    let _ = std::fs::remove_dir_all(&tmp);
    let w = r?;
    let v = Value::Array(w.words);
    write_json(&cache_dir().join(&name), &v)?;
    Ok((v, w.seconds, w.engine))
}

async fn ensure_probe(clip: &mut Value) -> Result<()> {
    if clip.f("width") == 0.0 {
        let info = media::probe(&clip.s("path")).await?;
        if let (Some(o), Some(i)) = (clip.as_object_mut(), info.as_object()) {
            for (k, v) in i {
                o.insert(k.clone(), v.clone());
            }
        }
    }
    Ok(())
}

/// stage 1 (light): listen, then the AI picks parts and scores them
async fn podcast_analyze(o: Value) -> Result<Value> {
    let set = get_settings();
    let mut clip = o["clip"].clone();
    let model = or(&o.s("model"), "seimbang").to_string();
    let lang = or(&o.s("lang"), "auto").to_string();
    let mode = or(&o.s("mode"), "ai").to_string();
    let jenis = or(&o.s("jenis"), "otomatis").to_string();
    let count = o.fo("count").unwrap_or(5.0) as usize;
    let all = o.b("all");
    let min = o.fo("min").unwrap_or(30.0);
    let max = o.fo("max").unwrap_or(60.0);
    let brief = o.s("brief");
    let brolls = o.arr("brolls");
    if mode == "ai" && set.dattio.key.is_empty() {
        return Err(anyhow!("{}", tr!("Add a DattioAI API key in Settings, or set \"How to pick clips\" to Offline.")));
    }
    ensure_probe(&mut clip).await?;
    let (words, listen_s, engine) = words_of(&clip, &model, &lang).await?;
    let ai_start = now_ms();
    let list = podcast::sentences(&podcast::words_of(&words));
    if list.len() < 3 {
        return Err(anyhow!("{}", tr!("There's too little speech to cut into clips.")));
    }
    let mut raws: Vec<Value> = vec![];
    let mut warning = String::new();
    if mode == "ai" {
        let parts = podcast::chunks(&list, 360.0);
        let each = count.min((count + parts.len() - 1) / parts.len() + 2);
        let r: Result<()> = async {
            for (i, part) in parts.iter().enumerate() {
                let label = tr!("AI reading part {0}/{1}", i + 1, parts.len());
                send(&format!("{label}: {}", tr!("waiting for the answer…")), Some(i as f64 / parts.len() as f64), None);
                let ask = podcast::prompt(part, &podcast::PromptOpt { count: each, all, min, max, brolls: &brolls, brief: &brief, jenis: &jenis });
                let key = &sha1_hex(&format!("{}{}", set.dattio.model, ask))[..16];
                // each part's answer is saved: if it fails midway, finished parts aren't repeated
                let (d, n, ask2, label2) = (set.dattio.clone(), parts.len(), ask.clone(), label.clone());
                let found = cached(&format!("ai.{key}.json"), || async move {
                    let mut attempt = 0;
                    loop {
                        let l3 = label2.clone();
                        let on_text = move |c: usize| send(&format!("{l3}: {}", tr!("AI writing the answer ({0} characters)…", c)), Some((i as f64 + 0.5) / n as f64), None);
                        match ai::chat(&d, json!(ask2), st(), Some(&on_text)).await {
                            Ok(answer) => return Ok(json!(ai::parse_json(&answer)?.arr("clips"))),
                            Err(e) => {
                                if is_cancel(&e) || regex::Regex::new(r"error 4\d\d").unwrap().is_match(&e.to_string()) || attempt >= 1 {
                                    return Err(e);
                                }
                                status(&tr!("{0}: failed, trying once more…", label2));
                                attempt += 1;
                            }
                        }
                    }
                })
                .await?;
                raws.extend(found.as_array().cloned().unwrap_or_default());
            }
            Ok(())
        }
        .await;
        if let Err(e) = r {
            if is_cancel(&e) {
                return Err(e);
            }
            warning = tr!("Online AI failed, so clips were picked offline. {0}", head(&e.to_string(), 220));
            raws.clear();
        }
    }
    let offline = mode != "ai" || !warning.is_empty();
    if offline {
        status(&tr!("Picking clips on this computer…"));
        raws = lokal::pick_local(&list, min, max, count, all, &jenis);
    }
    let mut picks = podcast::valid_picks(&raws, &list, min, max);
    if !all {
        picks.truncate(count);
    }
    if picks.is_empty() {
        return Err(anyhow!("{}", tr!("No matching parts found. Try changing the clip length or the instructions.")));
    }
    status(&tr!("Creating a thumbnail for each clip…"));
    for p in picks.iter_mut() {
        let t = (clip.f("duration") - 0.1).min(p.f("s") + 1.0);
        p["thumb"] = json!(app::thumb_of(&clip, t).await?);
    }
    Ok(json!({ "warning": warning, "sentences": list.len(), "picks": picks, "list": podcast::sen_json(&list),
        "timing": { "listen": listen_s, "engine": engine, "choose": ((now_ms() - ai_start) / 1000.0).round(), "mode": if offline { "offline" } else { "ai" } } }))
}

/// stage 2 (heavy), only for approved clips: speakers, faces, cuts, text
async fn podcast_build(o: Value) -> Result<Value> {
    let mut clip = o["clip"].clone();
    let model = or(&o.s("model"), "seimbang").to_string();
    let lang = or(&o.s("lang"), "auto").to_string();
    let picks = o.arr("picks");
    let brolls = o.arr("brolls");
    let opt = if o["opt"].is_object() { o["opt"].clone() } else { json!({}) };
    ensure_probe(&mut clip).await?;
    let (wv, _, _) = words_of(&clip, &model, &lang).await?;
    let words: Arc<Vec<Word>> = Arc::new(podcast::words_of(&wv));
    let list: Arc<Vec<Sen>> = Arc::new(podcast::sentences(&words));
    let clip = Arc::new(clip);
    let warning = Arc::new(Mutex::new(String::new()));
    let finished = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    // several clips are processed at once: faces in one clip, speaker recognition in another
    let limit = (num_cpus::get() / 4).clamp(2, 4).min(picks.len().max(1));
    let next = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let out: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(vec![Value::Null; picks.len()]));
    let picks = Arc::new(picks);
    let one = |i: usize| {
        let (clip, words, list, picks, opt, brolls, warning, finished, out) = (clip.clone(), words.clone(), list.clone(), picks.clone(), opt.clone(), brolls.clone(), warning.clone(), finished.clone(), out.clone());
        async move {
            let p = &picks[i];
            let n = picks.len();
            let say = |t: &str| {
                let f = finished.load(std::sync::atomic::Ordering::SeqCst);
                send(&tr!("Clip {0}/{1} ({2} done): {3}", i + 1, n, f, t), Some(f as f64 / n as f64), None);
            };
            let from = (p.f("s") - 0.3).max(0.0);
            let to = clip.f("duration").min(p.f("e") + 0.5);
            let mut track: Option<Value> = None;
            let mut info: Option<Value> = None;
            let mut scenes: Vec<f64> = vec![];
            let camera = opt.get("camera") != Some(&Value::Bool(false));
            if camera && clip.f("width") > 0.0 && !clip.b("image") {
                let key = format!("{}.{}-{}", clip.s("hash"), fixs(from, 1), fixs(to, 1));
                let src = src_of(&clip);
                say(&tr!("finding faces…"));
                let (s2, aspect) = (src.clone(), clip.f("width") / clip.f("height"));
                let t = cached(&format!("{key}.face2.json"), || async move { face::track(&s2, &[(from, to)], aspect, |_| {}).await }).await?;
                say(&tr!("finding camera angle changes…"));
                let s3 = src.clone();
                let sc = cached(&format!("{key}.scenes.json"), || async move { Ok(json!(media::scenes(&s3, from, to, 0.3).await?)) }).await?;
                scenes = sc.as_array().cloned().unwrap_or_default().iter().filter_map(|v| v.as_f64()).collect();
                if opt.get("speaker") != Some(&Value::Bool(false)) {
                    say(&tr!("recognizing who is speaking…"));
                    let spk = opt.fo("speakers").unwrap_or(2.0) as i32;
                    let s4 = src.clone();
                    let segs = match cached(&format!("{key}.voice{spk}.json"), || async move { speaker::diarize(&s4, from, to, &speaker_dir(), spk).await }).await {
                        Ok(v) => v,
                        Err(e) => {
                            if is_cancel(&e) {
                                return Err(e);
                            }
                            *warning.lock().unwrap() = format!("{}{})", tr!("Speaker recognition couldn't run, so the camera uses mouth movement only. ("), head(&e.to_string(), 120));
                            json!([])
                        }
                    };
                    let tr_list = t.as_array().cloned().unwrap_or_default();
                    info = Some(speaker::shots(&tr_list, &segs.as_array().cloned().unwrap_or_default(), p.f("s") - 0.2, p.f("e") + 0.4, opt.get("split") != Some(&Value::Bool(false)), &scenes));
                }
                track = Some(t);
            }
            say(&tr!("arranging cuts and captions…"));
            let tl = track.as_ref().and_then(|t| t.as_array().cloned());
            let (mut cuts, subs) = podcast::build(&clip["id"], &words, p, tl.as_deref(), info.as_ref(), &scenes, &opt);
            podcast::add_broll(&mut cuts, p, &brolls, &list);
            let mut x = p.clone();
            let length: f64 = cuts.iter().map(|c| c.f("end") - c.f("start")).sum();
            x["cuts"] = json!(cuts);
            x["subs"] = json!(subs);
            x["people"] = json!(info.as_ref().map(|i| i.arr("people").len()).unwrap_or(0));
            x["length"] = json!(fix(length, 1));
            out.lock().unwrap()[i] = x;
            finished.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok::<(), anyhow::Error>(())
        }
    };
    let workers = (0..limit).map(|_| {
        let (next, picks) = (next.clone(), picks.clone());
        let one = &one;
        async move {
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if i >= picks.len() {
                    return Ok::<(), anyhow::Error>(());
                }
                one(i).await?;
            }
        }
    });
    futures_util::future::try_join_all(workers).await?;
    let w = warning.lock().unwrap().clone();
    let picks_out = out.lock().unwrap().clone();
    Ok(json!({ "picks": picks_out, "warning": w }))
}

// ---------- background downloads (you can keep working) ----------
static DOWNLOADS: Lazy<Arc<Mutex<Vec<Value>>>> = Lazy::new(|| {
    let list = read_json(&data_dir().join("unduhan.json")).and_then(|v| v.as_array().cloned()).unwrap_or_default();
    Arc::new(Mutex::new(
        list.into_iter()
            .map(|mut d| {
                if d.s("status") == "berjalan" {
                    d["status"] = json!("terhenti");
                    d["text"] = json!(tr!("Stopped because ClipAI was closed"));
                }
                d
            })
            .collect(),
    ))
});
static DL_JOBS: Lazy<Mutex<HashMap<String, Arc<Job>>>> = Lazy::new(Default::default);
static DL_SAVE: Lazy<Mutex<f64>> = Lazy::new(|| Mutex::new(0.0));

fn dl_list() -> Arc<Mutex<Vec<Value>>> {
    DOWNLOADS.clone()
}
fn dl_save() {
    // saved at most every half second
    let stamp = now_ms();
    *DL_SAVE.lock().unwrap() = stamp;
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if *DL_SAVE.lock().unwrap() != stamp {
            return;
        }
        let list: Vec<Value> = dl_list().lock().unwrap().iter().take(200).cloned().collect();
        let _ = write_json(&data_dir().join("unduhan.json"), &json!(list));
    });
}
fn dl_send(d: &Value) {
    emit("dl", d.clone());
}
fn dl_update(id: &str, f: impl FnOnce(&mut Value)) -> Option<Value> {
    let list = dl_list();
    let mut l = list.lock().unwrap();
    let d = l.iter_mut().find(|x| x.s("id") == id)?;
    f(d);
    Some(d.clone())
}

async fn dl_run(id: String) {
    let job = Arc::new(Job::default());
    DL_JOBS.lock().unwrap().insert(id.clone(), job.clone());
    let Some(d) = dl_update(&id, |d| {
        d["status"] = json!("berjalan");
        d["progress"] = json!(0);
        d["text"] = json!(tr!("Preparing…"));
        d["error"] = json!("");
    }) else {
        return;
    };
    dl_send(&d);
    dl_save();
    let last = Arc::new(Mutex::new(0f64));
    let id2 = id.clone();
    let rep: Reporter = Arc::new(move |text: &str, p: Option<f64>| {
        if let Some(d) = dl_update(&id2, |d| {
            if let Some(p) = p {
                d["progress"] = json!(p);
            }
            d["text"] = json!(text);
        }) {
            let mut l = last.lock().unwrap();
            if now_ms() - *l > 250.0 {
                *l = now_ms();
                dl_send(&d);
            }
        }
    });
    let o = json!({ "url": d["url"], "format": d["format"], "height": d["height"], "id": d["vid"], "folder": d["folder"] });
    let r = alat::yt_download(&o, rep, &job).await;
    let d = dl_update(&id, |d| match r {
        Ok(f) => {
            d["size"] = json!(std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0));
            d["file"] = json!(f.to_string_lossy());
            d["status"] = json!("selesai");
            d["progress"] = json!(1);
            d["text"] = json!(tr!("Done"));
            d["done"] = json!(now_ms());
        }
        Err(e) => {
            if job.is_cancelled() {
                d["status"] = json!("dibatalkan");
                d["text"] = json!(CANCELLED_MSG);
            } else {
                d["status"] = json!("gagal");
                d["text"] = json!(tr!("Failed"));
                d["error"] = json!(e.to_string());
            }
        }
    });
    DL_JOBS.lock().unwrap().remove(&id);
    if let Some(d) = d {
        dl_send(&d);
    }
    dl_save();
}

/// add the downloaded file to Media in the background; progress shows in the download list
fn dl_reporter(id: String) -> Reporter {
    let last = Arc::new(Mutex::new(0f64));
    Arc::new(move |text: &str, p: Option<f64>| {
        let prep = regex::Regex::new(r"^(Menyiapkan|Preparing) .*?…$").unwrap();
        let t = if prep.is_match(text) { tr!("Preparing video for editing…") } else { text.to_string() };
        if let Some(d) = dl_update(&id, |d| {
            d["importing"] = json!(true);
            d["text"] = json!(t);
            if let Some(p) = p {
                d["progress"] = json!(p);
            }
        }) {
            let mut l = last.lock().unwrap();
            if now_ms() - *l > 300.0 {
                *l = now_ms();
                dl_send(&d);
            }
        }
    })
}
async fn import_bg(file: &str, id: &str) -> Result<Value> {
    let r = app::import_media(file, "video", Some(dl_reporter(id.to_string()))).await;
    if let Some(d) = dl_update(id, |d| {
        d["importing"] = json!(false);
        d["text"] = json!(tr!("Done"));
        d["progress"] = json!(1);
        d["imported"] = json!(true);
    }) {
        dl_send(&d);
        dl_save();
    }
    r
}

// ---------- export ----------
struct Pending {
    out: PathBuf,
    job: Value,
    ctx: tokio::task::JoinHandle<Result<render::Ctx>>,
}
static PENDING: Lazy<Mutex<Option<Pending>>> = Lazy::new(|| Mutex::new(None));

fn stage_reporter(stage: &'static str) -> Reporter {
    Arc::new(move |t: &str, p: Option<f64>| send(t, p, Some(stage)))
}

async fn export_once(mut job: Value) -> Result<Value> {
    let ext = if job["exportOptions"].s("format") == "mov" { "mov" } else { "mp4" };
    let out = if !job.s("outputPath").is_empty() {
        Some(PathBuf::from(job.s("outputPath")))
    } else {
        let t = regex::Regex::new(r#"[\\/:*?"<>|]"#).unwrap().replace_all(or(&job.s("title"), "video-jadi"), "").to_string();
        save_dialog(&format!("{t}.{ext}"), ext).await
    };
    let Some(out) = out else {
        render::drop_overlay().await;
        return Ok(Value::Null);
    };
    job["output"] = json!(out.to_string_lossy());
    let r = render::render(&mut job, status_reporter()).await;
    render::drop_overlay().await;
    r?;
    Ok(json!(out.to_string_lossy()))
}

async fn export_begin(mut job: Value) -> Result<Value> {
    let out = free_name(Path::new(&job.s("outputPath")));
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    job["output"] = json!(out.to_string_lossy());
    let mut j2 = job.clone();
    let ctx = tokio::spawn(async move { render::prepare(&mut j2, stage_reporter("video")).await });
    *PENDING.lock().unwrap() = Some(Pending { out: out.clone(), job, ctx });
    Ok(json!(out.to_string_lossy()))
}

async fn export_end(o: Value) -> Result<Value> {
    let p = PENDING.lock().unwrap().take().ok_or_else(|| anyhow!("{}", tr!("Export hasn't started.")))?;
    let r: Result<Value> = async {
        let ctx = p.ctx.await.map_err(|e| anyhow!("{e}"))??;
        let mut job = p.job.clone();
        job["overlayList"] = o["overlayList"].clone();
        job["textInOverlay"] = o["textInOverlay"].clone();
        let mut res = render::finish(ctx, &job, stage_reporter("simpan")).await?;
        res["path"] = json!(p.out.to_string_lossy());
        Ok(res)
    }
    .await;
    if r.is_err() {
        let _ = std::fs::remove_file(&p.out);
    }
    render::drop_overlay().await;
    r
}

