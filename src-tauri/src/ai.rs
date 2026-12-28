//! AI providers: OpenAI-compatible (DattioAI and similar) for text, Gemini for watching & listening.
use crate::app::Dattio;
use crate::plan::strip_emoji;
use crate::util::*;
use anyhow::{anyhow, Result};
use futures_util::StreamExt;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::time::Duration;

pub const DEFAULT_BASE: &str = "https://api.dattioai.com/v1";
pub const DEFAULT_MODEL: &str = "kimi-k2.8";
pub const GEMINI_DEFAULT_MODEL: &str = "gemini-3.8-flash";

pub type Status<'a> = &'a (dyn Fn(&str) + Send + Sync);
pub fn no_status(_: &str) {}

fn http() -> reqwest::Client {
    static C: Lazy<reqwest::Client> = Lazy::new(|| {
        reqwest::Client::builder().user_agent("ClipAI").redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(30)).build().unwrap()
    });
    C.clone()
}

/// runs a request until it finishes or the Cancel button is pressed
pub async fn cancellable<T>(fut: impl std::future::Future<Output = Result<T>>) -> Result<T> {
    tokio::pin!(fut);
    loop {
        tokio::select! {
            r = &mut fut => return r,
            _ = tokio::time::sleep(Duration::from_millis(200)) => { if is_cancelled() { return Err(cancelled_err()); } }
        }
    }
}
async fn sleep_s(s: u64) -> Result<()> {
    for _ in 0..s * 5 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        check_cancel()?;
    }
    Ok(())
}

// ================= OpenAI-compatible (DattioAI) =================
fn base_url(base: &str) -> Result<String> {
    static TAIL: Lazy<Regex> = Lazy::new(|| Regex::new(r"/(chat/completions|messages|models)$").unwrap());
    let b = if base.trim().is_empty() { DEFAULT_BASE } else { base.trim() };
    let b = TAIL.replace(b.trim_end_matches('/'), "").to_string();
    if !b.starts_with("https://") && !Regex::new(r"^http://127\.0\.0\.1[:/]").unwrap().is_match(&b) {
        return Err(anyhow!("{}", tr!("Base URL must start with https://")));
    }
    Ok(b)
}
/// strip spaces, quotes, "Bearer " and invisible characters from copy-paste
pub fn clean_key(k: &str) -> String {
    static RE: Lazy<Regex> = Lazy::new(|| Regex::new("[\\s\u{200B}-\u{200D}\u{FEFF}\"'`]").unwrap());
    static B: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^Bearer:?").unwrap());
    B.replace(&RE.replace_all(k, ""), "").to_string()
}
fn other_base(b: &str) -> &'static str {
    if b.contains("bandelbanget") { DEFAULT_BASE } else { "https://bandelbanget.xyz/v1" }
}

async fn request(cfg: &Dattio, path: &str, body: Option<Value>, on_status: Status<'_>, on_text: Option<&(dyn Fn(usize) + Send + Sync)>) -> Result<Value> {
    if cfg.key.is_empty() {
        return Err(anyhow!("{}", tr!("No DattioAI API key yet (Settings button).")));
    }
    let stream = body.as_ref().map_or(false, |b| b.b("stream"));
    let mut attempt = 0;
    loop {
        let url = base_url(&cfg.base)?;
        let key = clean_key(&cfg.key);
        let mut rq = if body.is_some() { http().post(format!("{url}{path}")) } else { http().get(format!("{url}{path}")) };
        rq = rq.bearer_auth(&key);
        if let Some(b) = &body {
            rq = rq.json(b);
        }
        let res = cancellable(async { rq.send().await.map_err(|e| anyhow!("{}", tr!("Couldn't reach {0} ({1}). Check your internet, antivirus, or firewall.", url, short_err(&e)))) }).await?;
        let status = res.status().as_u16();
        if res.status().is_success() && stream {
            return cancellable(read_stream(res, on_text)).await.map_err(|e| if is_cancel(&e) { e } else { anyhow!("{}", tr!("The response from {0} was cut off ({1}).", url, e)) });
        }
        let text = cancellable(async { Ok(res.text().await.unwrap_or_default()) }).await?;
        if (200..300).contains(&status) {
            return serde_json::from_str(&text).map_err(|_| anyhow!("{}", tr!("The server's response isn't JSON. Check the Base URL in Settings.")));
        }
        if [429, 500, 502, 503, 504].contains(&status) && attempt < 3 {
            let wait = 10 * (attempt + 1);
            on_status(&tr!("AI server busy ({0}), retrying in {1} seconds…", status, wait));
            sleep_s(wait).await?;
            attempt += 1;
            continue;
        }
        let mut msg = text.clone();
        if let Ok(j) = serde_json::from_str::<Value>(&text) {
            let m = j["error"]["message"].as_str().map(|s| s.to_string()).or(j["message"].as_str().map(|s| s.to_string())).or(j["error"].as_str().map(|s| s.to_string()));
            if let Some(m) = m {
                msg = m;
            }
        }
        let hint = match status {
            401 => tr!("Key rejected by {0}. If the key is correct, change the Base URL to {1} and test again. ", url, other_base(&url)),
            403 => tr!("Access blocked by the server (could be your plan, the model, or the network). "),
            402 | 429 => tr!("Check your remaining token quota. "),
            _ => String::new(),
        };
        return Err(anyhow!("{hint}[error {status}, key …{}] {}", tail(&key, 4), head(&msg, 200)));
    }
}

fn short_err(e: &reqwest::Error) -> String {
    use std::error::Error;
    let mut s = e.to_string();
    let mut src = e.source();
    while let Some(x) = src {
        s = x.to_string();
        src = x.source();
    }
    head(&s, 120)
}

/// the answer is streamed in small pieces (SSE), so long answers aren't cut off midway
async fn read_stream(res: reqwest::Response, on_text: Option<&(dyn Fn(usize) + Send + Sync)>) -> Result<Value> {
    let mut buffer = String::new();
    let mut text = String::new();
    let mut raw = String::new();
    let mut seen = false;
    let mut s = res.bytes_stream();
    let mut pending: Vec<u8> = vec![];
    let line = |l: &str, text: &mut String, seen: &mut bool| -> Result<()> {
        let Some(data) = l.strip_prefix("data:") else { return Ok(()) };
        let data = data.trim();
        if data == "[DONE]" {
            return Ok(());
        }
        let Ok(j) = serde_json::from_str::<Value>(data) else { return Ok(()) };
        if !j["error"].is_null() {
            let m = j["error"]["message"].as_str().map(|s| s.to_string()).unwrap_or(j["error"].to_string());
            return Err(anyhow!("{}", head(&m, 200)));
        }
        *seen = true;
        let c = &j["choices"][0];
        let piece = c["delta"]["content"].as_str().or(c["message"]["content"].as_str()).unwrap_or("");
        text.push_str(piece);
        if let Some(f) = on_text {
            f(text.chars().count());
        }
        Ok(())
    };
    while let Some(chunk) = s.next().await {
        pending.extend_from_slice(&chunk?);
        // keep incomplete UTF-8 bytes for the next chunk
        let valid = match std::str::from_utf8(&pending) {
            Ok(_) => pending.len(),
            Err(e) => e.valid_up_to(),
        };
        let st = String::from_utf8_lossy(&pending[..valid]).to_string();
        pending.drain(..valid);
        if !seen {
            raw.push_str(&st);
        }
        buffer.push_str(&st);
        let mut parts: Vec<String> = buffer.split('\n').map(|x| x.to_string()).collect();
        buffer = parts.pop().unwrap_or_default();
        for p in parts {
            line(p.trim_end_matches('\r'), &mut text, &mut seen)?;
        }
    }
    let b = buffer.clone();
    line(b.trim_end_matches('\r'), &mut text, &mut seen)?;
    // servers without streaming reply with plain JSON
    if seen {
        Ok(json!({ "choices": [{ "message": { "content": text } }] }))
    } else {
        Ok(serde_json::from_str(&raw)?)
    }
}

pub async fn chat(cfg: &Dattio, content: Value, on_status: Status<'_>, on_text: Option<&(dyn Fn(usize) + Send + Sync)>) -> Result<String> {
    let model = if cfg.model.is_empty() { DEFAULT_MODEL } else { &cfg.model };
    let j = request(cfg, "/chat/completions", Some(json!({ "model": model, "messages": [{ "role": "user", "content": content }], "stream": true })), on_status, on_text).await?;
    let text = j["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string();
    if text.is_empty() {
        return Err(anyhow!("{}", tr!("The AI gave no answer.")));
    }
    Ok(text)
}

/// other models often wrap the JSON in explanations or <think>
pub fn parse_json(text: &str) -> Result<Value> {
    static THINK: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?s)<think>.*?</think>").unwrap());
    let clean = THINK.replace_all(text, "").to_string();
    let (a, b) = (clean.find('{'), clean.rfind('}'));
    let err = || anyhow!("{}", tr!("Couldn't read the AI's answer. Try again or choose another model."));
    match (a, b) {
        (Some(a), Some(b)) if b > a => serde_json::from_str::<Value>(&clean[a..=b]).map(strip_emoji).map_err(|_| err()),
        _ => Err(err()),
    }
}

fn image(b64: &str) -> Value {
    json!({ "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{b64}") } })
}

/// test whether the model really sees the image instead of guessing
pub async fn can_see(cfg: &Dattio, b64: &str, expected: &[Vec<String>]) -> Result<bool> {
    let content = json!([{ "type": "text", "text": "This image contains 3 vertical color bands. Name their colors from left to right in English. Reply only with JSON: {\"warna\":[\"..\",\"..\",\"..\"]}. If you cannot see the image, reply {\"warna\":[]}." }, image(b64)]);
    match chat(cfg, content, &no_status, None).await {
        Ok(answer) => {
            let got: Vec<String> = parse_json(&answer).map(|j| j.arr("warna").iter().map(|w| w.as_str().unwrap_or("").to_lowercase()).collect()).unwrap_or_default();
            Ok(expected.iter().enumerate().all(|(i, names)| names.iter().any(|n| got.get(i).map_or(false, |g| g.contains(n.as_str())))))
        }
        Err(e) => {
            if Regex::new(r"error (400|415|422)[\],]").unwrap().is_match(&e.to_string()) {
                Ok(false)
            } else {
                Err(e)
            }
        }
    }
}

pub async fn analyze_frames(cfg: &Dattio, frames: &[Value], duration: f64, on_status: Status<'_>) -> Result<Value> {
    let mut content = vec![json!({ "type": "text", "text": format!("These are consecutive frames from one video that is {:.1} seconds long. Group them into consecutive scenes that cover the whole video.
Reply only with JSON: {{\"summary\":\"what the video shows, 1-2 sentences\",\"segments\":[{{\"start\":0,\"end\":4.5,\"visual\":\"what is visible\",\"quality\":1-5}}]}}
Times are numbers of seconds. Give low quality to blurry, dark, shaky footage or people not ready.", duration) })];
    for f in frames {
        content.push(json!({ "type": "text", "text": format!("Second {}:", num(f.f("t"))) }));
        content.push(image(&f.s("b64")));
    }
    parse_json(&chat(cfg, Value::Array(content), on_status, None).await?)
}

pub async fn list_models(cfg: &Dattio) -> Result<Value> {
    let j = request(cfg, "/models", None, &no_status, None).await?;
    let mut ids: Vec<String> = j.arr("data").iter().map(|m| m.s("id")).filter(|s| !s.is_empty()).collect();
    ids.sort();
    Ok(json!(ids))
}

// ================= Gemini =================
fn g_base() -> String {
    std::env::var("POTONGIN_API_BASE").unwrap_or_else(|_| "https://generativelanguage.googleapis.com".into())
}
fn g_explain(status: u16, body: &str) -> String {
    let msg = serde_json::from_str::<Value>(body).ok().and_then(|j| j["error"]["message"].as_str().map(|s| s.to_string())).unwrap_or(body.to_string());
    if status == 429 {
        return format!("{}{})", tr!("Gemini quota exceeded or too many requests. Wait a few minutes or choose another model in Settings. ("), head(&msg, 160));
    }
    if status == 401 || status == 403 || msg.to_lowercase().contains("api key") {
        return format!("{}{})", tr!("Gemini API key rejected. Check it in Settings. ("), head(&msg, 160));
    }
    if status == 404 {
        return format!("{}{})", tr!("Model unavailable. Choose another model in Settings. ("), head(&msg, 160));
    }
    tr!("Gemini error {0}: {1}", status, head(&msg, 250))
}

async fn g_call(make: impl Fn() -> reqwest::RequestBuilder, key: &str, on_status: Status<'_>) -> Result<reqwest::Response> {
    if key.is_empty() {
        return Err(anyhow!("{}", tr!("No Gemini API key yet (Settings button).")));
    }
    let mut attempt = 0;
    loop {
        let res = cancellable(async { Ok(make().header("x-goog-api-key", key).send().await?) }).await?;
        if res.status().is_success() {
            return Ok(res);
        }
        let st = res.status().as_u16();
        let body = res.text().await.unwrap_or_default();
        if [429, 500, 502, 503].contains(&st) && attempt < 3 {
            let wait = 15 * (attempt + 1);
            on_status(&tr!("Gemini server busy ({0}), retrying in {1} seconds…", st, wait));
            sleep_s(wait).await?;
            attempt += 1;
            continue;
        }
        return Err(anyhow!("{}", g_explain(st, &body)));
    }
}

async fn g_upload(key: &str, file: &str, mime: &str, on_status: Status<'_>) -> Result<Value> {
    let data = tokio::fs::read(file).await?;
    let len = data.len();
    let start = g_call(
        || {
            http()
                .post(format!("{}/upload/v1beta/files", g_base()))
                .header("X-Goog-Upload-Protocol", "resumable")
                .header("X-Goog-Upload-Command", "start")
                .header("X-Goog-Upload-Header-Content-Length", len.to_string())
                .header("X-Goog-Upload-Header-Content-Type", mime)
                .json(&json!({ "file": { "display_name": "potongin" } }))
        },
        key,
        on_status,
    )
    .await?;
    let url = start.headers().get("x-goog-upload-url").and_then(|v| v.to_str().ok()).map(|s| s.to_string()).ok_or_else(|| anyhow!("{}", tr!("Couldn't start the upload to Gemini.")))?;
    let done = g_call(|| http().post(&url).header("X-Goog-Upload-Offset", "0").header("X-Goog-Upload-Command", "upload, finalize").body(data.clone()), key, on_status).await?;
    let mut f = done.json::<Value>().await?["file"].clone();
    let mut i = 0;
    while f.s("state") == "PROCESSING" && i < 300 {
        sleep_s(2).await?;
        let name = f.s("name");
        f = g_call(|| http().get(format!("{}/v1beta/{name}", g_base())), key, on_status).await?.json().await?;
        i += 1;
    }
    if !f.s("state").is_empty() && f.s("state") != "ACTIVE" {
        return Err(anyhow!("{}", tr!("Gemini couldn't process the file.")));
    }
    Ok(f)
}

async fn generate_json(key: &str, model: &str, parts: Value, on_status: Status<'_>) -> Result<Value> {
    let m = if model.is_empty() { GEMINI_DEFAULT_MODEL } else { model };
    let url = format!("{}/v1beta/models/{}:generateContent", g_base(), urlencoding::encode(m));
    let body = json!({ "contents": [{ "role": "user", "parts": parts }], "generationConfig": { "responseMimeType": "application/json" } });
    let j: Value = g_call(|| http().post(&url).json(&body), key, on_status).await?.json().await?;
    let text: String = j["candidates"][0]["content"].arr("parts").iter().filter(|p| !p.b("thought")).map(|p| p.s("text")).collect();
    if text.is_empty() {
        let br = j["promptFeedback"].s("blockReason");
        return Err(anyhow!("{}{}", tr!("Gemini gave no answer"), if br.is_empty() { ".".to_string() } else { tr!(" (blocked: {0})", br) }));
    }
    static FENCE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^```(json)?|```$").unwrap());
    serde_json::from_str::<Value>(FENCE.replace_all(text.trim(), "").trim()).map(strip_emoji).map_err(|_| anyhow!("{}", tr!("Couldn't read the AI's answer. Please try again.")))
}

async fn with_file(key: &str, model: &str, file: &str, mime: &str, text: String, on_status: Status<'_>) -> Result<Value> {
    let f = g_upload(key, file, mime, on_status).await?;
    let part = json!({ "file_data": { "mime_type": mime, "file_uri": f["uri"] } });
    let r = generate_json(key, model, json!([part, { "text": text }]), on_status).await;
    // delete from Google's server after use
    let (name, key2) = (f.s("name"), key.to_string());
    tokio::spawn(async move {
        let _ = http().delete(format!("{}/v1beta/{name}", g_base())).header("x-goog-api-key", key2).send().await;
    });
    r
}

const TIME_RULE: &str = "All times are NUMBERS of seconds from the start of the file (e.g. minute 1 second 15.5 is written 75.5).";

pub async fn analyze_clip(key: &str, model: &str, file: &str, duration: f64, on_status: Status<'_>) -> Result<Value> {
    let text = format!("You are a video editing assistant. The file is {duration:.1} seconds long. Split the ENTIRE video into consecutive scenes (2-15 seconds each). {TIME_RULE}
Reply with JSON: {{\"summary\":\"what the video shows, 1-2 sentences\",\"segments\":[{{\"start\":0,\"end\":4.5,\"visual\":\"what is visible\",\"speech\":\"exact words spoken in their original language, empty if none\",\"quality\":1-5}}]}}
Give low quality to: shaky, blurry, dark, bad takes, people not ready, covered camera.");
    with_file(key, model, file, "video/mp4", text, on_status).await
}

pub async fn transcribe_vo(key: &str, model: &str, file: &str, duration: f64, on_status: Status<'_>) -> Result<Value> {
    let text = format!("Transcribe this voice-over ({duration:.1} seconds long) in short phrases, in its original language. {TIME_RULE}
Reply with JSON: {{\"segments\":[{{\"start\":0,\"end\":2.1,\"text\":\"...\"}}]}}");
    with_file(key, model, file, "audio/mp3", text, on_status).await
}

fn ui_language() -> &'static str {
    if lang() == "id" { "Indonesian" } else { "English" }
}

/// input: { brief, clips, analyses, vo, target, current, revision }
pub fn plan_prompt(input: &Value) -> String {
    let analyses = &input["analyses"];
    let catalog: Vec<Value> = input.arr("clips").iter().map(|c| {
        let a = &analyses[c.s("id")];
        let mut o = json!({ "clip_id": c["id"], "name": c["name"], "duration": fix(c.f("duration"), 1), "summary": a["summary"], "scenes": a["segments"], "speech_spans": a["speechSpans"] });
        if !c.s("note").is_empty() { o["user_note"] = json!(c.s("note")); }
        // drop empty fields like JSON.stringify drops undefined
        if let Some(m) = o.as_object_mut() { m.retain(|_, v| !v.is_null()); }
        o
    }).collect();
    let vo = &input["vo"];
    let vo_txt = if vo.is_object() { format!("\nVOICE-OVER (the visuals must match the sentence being spoken at the same time):\n{}", vo["segments"]) } else { String::new() };
    let target = input.f("target");
    let target_txt = if target > 0.0 { format!("\nThe TOTAL video length must be about {target:.1} seconds.") } else { String::new() };
    let current = input.arr("current");
    let cur_txt = if input["current"].is_array() {
        let c: Vec<Value> = current.iter().map(|c| json!({ "clip_id": c["clipId"], "start": c["start"], "end": c["end"] })).collect();
        format!("\nCURRENT EDIT:\n{}\n\nREQUESTED REVISION (change only what is needed):\n{}", Value::Array(c), input.s("revision"))
    } else {
        String::new()
    };
    format!("You are a professional video editor. Arrange the footage into ONE video that matches the request.

REQUEST:
{}
{vo_txt}
{target_txt}

FOOTAGE CATALOG:
{}
{cur_txt}

RULES: use only clip_id values from the catalog; start/end must be within the clip duration; prefer high quality; don't repeat the same part; don't cut in the middle of a sentence; open with the most engaging scene (hook).
{TIME_RULE}
Write \"title\" and \"explanation\" in {}.
Reply with JSON: {{\"title\":\"short title\",\"explanation\":\"how the edit is arranged\",\"cuts\":[{{\"clip_id\":\"c1\",\"start\":0,\"end\":3.5,\"note\":\"why it was used\"}}]}}", input.s("brief"), Value::Array(catalog), ui_language())
}

pub async fn make_plan(key: &str, model: &str, input: &Value, on_status: Status<'_>) -> Result<Value> {
    generate_json(key, model, json!([{ "text": plan_prompt(input) }]), on_status).await
}

pub async fn gemini_models(key: &str) -> Result<Value> {
    let j: Value = g_call(|| http().get(format!("{}/v1beta/models?pageSize=200", g_base())), key, &no_status).await?.json().await?;
    let bad = Regex::new("image|tts|audio|live|embedding|transcri|omni|robotics|computer").unwrap();
    let mut list: Vec<String> = j.arr("models").iter()
        .filter(|m| m.arr("supportedGenerationMethods").iter().any(|x| x == "generateContent"))
        .map(|m| m.s("name").trim_start_matches("models/").to_string())
        .filter(|n| n.starts_with("gemini") && !bad.is_match(n)).collect();
    list.sort();
    Ok(json!(list))
}
