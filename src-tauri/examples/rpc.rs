//! Test harness: reads one JSON request per line ({"name":..,"args":[..]}) and prints each answer.
use std::io::BufRead;

#[tokio::main]
async fn main() {
    std::env::set_var("CLIPAI_ECHO", "1");
    clipai_lib::init_headless();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let v: serde_json::Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                println!("{}", serde_json::json!({ "ok": false, "error": e.to_string() }));
                continue;
            }
        };
        let name = v["name"].as_str().unwrap_or("").to_string();
        let args = v["args"].as_array().cloned().unwrap_or_default();
        let r = clipai_lib::call_headless(&name, args).await;
        println!("{r}");
    }
}
