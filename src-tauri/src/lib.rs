//! ClipAI desktop app (Tauri). The window keeps its existing interface; every request it makes
//! through `window.api.call(name, ...args)` is answered here in Rust.
#[macro_use]
pub mod util;
pub mod ai;
pub mod alat;
pub mod app;
pub mod brain;
pub mod dispatch;
pub mod face;
pub mod jenis;
pub mod lokal;
pub mod media;
pub mod plan;
pub mod podcast;
pub mod render;
pub mod secret;
pub mod smart;
pub mod speaker;
pub mod transcribe;

use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::{Emitter, Manager};
use util::*;

/// one request from the window; answers { ok, data } or { ok: false, error }
#[tauri::command]
async fn call(name: String, args: Vec<Value>) -> Value {
    match dispatch::dispatch(&name, args).await {
        Ok(data) => json!({ "ok": true, "data": data }),
        Err(e) => {
            let msg = e.to_string();
            eprintln!("[{name}] {msg}");
            json!({ "ok": false, "error": msg })
        }
    }
}

/// raw RGBA text-layer frames from the window, sent without JSON for speed
#[tauri::command]
async fn overlay_raw(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let count: f64 = request.headers().get("x-count").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let data = match request.body() {
        tauri::ipc::InvokeBody::Raw(b) => Some(b.clone()),
        // webviews without binary IPC (Linux) send the bytes as a JSON array or object
        tauri::ipc::InvokeBody::Json(Value::Array(a)) => Some(a.iter().map(|v| v.as_u64().unwrap_or(0) as u8).collect()),
        tauri::ipc::InvokeBody::Json(Value::Object(o)) => {
            let mut v: Vec<(usize, u8)> = o.iter().filter_map(|(k, x)| Some((k.parse().ok()?, x.as_u64()? as u8))).collect();
            v.sort_by_key(|x| x.0);
            Some(v.into_iter().map(|x| x.1).collect())
        }
        _ => None,
    };
    render::overlay_raw(data, count).await.map_err(|e| e.to_string())
}

/// answer to a 3D-transition frame the export asked the window to draw
#[tauri::command]
fn glframe_done(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let id: u64 = request.headers().get("x-id").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    let data = match request.body() {
        tauri::ipc::InvokeBody::Raw(b) => b.clone(),
        tauri::ipc::InvokeBody::Json(v) => v.as_str().map(|s| s.as_bytes().to_vec()).unwrap_or_default(),
    };
    render::glframe_answer(id, data);
    Ok(())
}

fn data_folder() -> PathBuf {
    if let Ok(d) = std::env::var("CLIPAI_DATA") {
        return PathBuf::from(d);
    }
    // same folder as ClipAI 1.x, so keys, projects, and downloads carry over
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("Potongin")
}

/// for tests without a window (examples/rpc.rs): same folders and helper programs as the app
pub fn init_headless() {
    let data = data_folder();
    let _ = std::fs::create_dir_all(&data);
    let _ = DATA_DIR.set(data.clone());
    let lang = read_json(&data.join("settings.json")).map(|s| s.s("lang")).unwrap_or_default();
    set_lang(if lang == "id" { "id" } else { "en" });
    let res = std::env::var("CLIPAI_BIN").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("../bin"));
    let _ = RES_DIR.set(res.clone());
    let _ = FFMPEG.set(std::env::var("CLIPAI_FFMPEG").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("ffmpeg")));
}
pub async fn call_headless(name: &str, args: Vec<Value>) -> Value {
    call(name.to_string(), args).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data = data_folder();
    let _ = std::fs::create_dir_all(&data);
    let _ = DATA_DIR.set(data.clone());
    let lang = read_json(&data.join("settings.json")).map(|s| s.s("lang")).unwrap_or_default();
    set_lang(if lang == "id" { "id" } else { "en" });

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![call, overlay_raw, glframe_done])
        // fast path for large binary data (text-layer frames): a plain POST to clipai://localhost/…
        .register_asynchronous_uri_scheme_protocol("clipai", |_ctx, req, responder| {
            let path = req.uri().path().to_string();
            let query = req.uri().query().unwrap_or("").to_string();
            let body = req.body().to_vec();
            let method = req.method().clone();
            tauri::async_runtime::spawn(async move {
                let cors = |b: tauri::http::response::Builder| {
                    b.header("Access-Control-Allow-Origin", "*").header("Access-Control-Allow-Methods", "POST, OPTIONS").header("Access-Control-Allow-Headers", "*")
                };
                if method == tauri::http::Method::OPTIONS {
                    let _ = responder.respond(cors(tauri::http::Response::builder()).status(204).body(Vec::new()).unwrap());
                    return;
                }
                let count: f64 = query.split('&').find_map(|kv| kv.strip_prefix("count=")).and_then(|v| v.parse().ok()).unwrap_or(1.0);
                let r = match path.as_str() {
                    "/overlay" => render::overlay_raw(Some(body), count).await,
                    _ => Err(anyhow::anyhow!("not found")),
                };
                let (status, text) = match r {
                    Ok(_) => (200, String::new()),
                    Err(e) => (500, e.to_string()),
                };
                let _ = responder.respond(cors(tauri::http::Response::builder()).status(status).header("Content-Type", "text/plain").body(text.into_bytes()).unwrap());
            });
        })
        .setup(move |a| {
            let _ = APP.set(a.handle().clone());
            // helper programs: next to the app when installed, ./bin when developing
            let res = std::env::var("CLIPAI_BIN").map(PathBuf::from).unwrap_or_else(|_| {
                let r = a.path().resource_dir().unwrap_or_default();
                if r.join(exe_name("ffmpeg")).exists() { r } else { PathBuf::from("../bin") }
            });
            let _ = RES_DIR.set(res.clone());
            let ff = std::env::var("CLIPAI_FFMPEG").map(PathBuf::from).unwrap_or_else(|_| {
                let p = res.join(exe_name("ffmpeg"));
                if p.exists() { p } else { PathBuf::from("ffmpeg") }
            });
            let _ = FFMPEG.set(ff);
            let version = a.package_info().version.to_string();
            let init = format!("window.__CLIPAI = {};", json!({ "lang": crate::util::lang(), "version": version }));
            let win = tauri::WebviewWindowBuilder::new(a, "main", tauri::WebviewUrl::App("ui/index.html".into()))
                .title(format!("ClipAI {version}"))
                .inner_size(1360.0, 850.0)
                .min_inner_size(1100.0, 680.0)
                .background_color(tauri::window::Color(17, 19, 23, 255))
                .initialization_script(&init)
                .build()?;
            // Linux (WebKitGTK): let the window POST to clipai:// (Windows needs nothing extra)
            #[cfg(target_os = "linux")]
            let _ = win.with_webview(|wv| {
                use webkit2gtk::{SecurityManagerExt, WebContextExt, WebViewExt};
                if let Some(sm) = wv.inner().context().and_then(|c| c.security_manager()) {
                    sm.register_uri_scheme_as_cors_enabled("clipai");
                }
            });
            // files dropped from Explorer: the window gets their real paths
            win.on_window_event(|e| {
                if let tauri::WindowEvent::DragDrop(d) = e {
                    match d {
                        tauri::DragDropEvent::Drop { paths, position } => {
                            let list: Vec<String> = paths.iter().map(|p| p.to_string_lossy().to_string()).collect();
                            emit("drop-files", json!({ "paths": list, "x": position.x, "y": position.y }));
                        }
                        tauri::DragDropEvent::Enter { .. } => emit("drop-hover", json!(true)),
                        tauri::DragDropEvent::Leave => emit("drop-hover", json!(false)),
                        _ => {}
                    }
                }
            });
            let _ = win.emit("ready", ());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while starting ClipAI")
        .run(|_app, e| {
            if let tauri::RunEvent::Exit = e {
                cancel_all();
            }
        });
}
