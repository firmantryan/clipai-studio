//! Picking clips without online AI: scores each part by how it's spoken. Fast, but doesn't "understand" the content.
use crate::podcast::Sen;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

static PANCING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\b(secret|turns out|never|don't|most|important|mistake|tips?|how to|why|imagine|seriously|honestly|crazy|problem|first time|learn|fail|success|money|business|life|afraid|regret|must|fact|danger|solution|the key|believe|rahasia|ternyata|jangan|paling|penting|salah|kesalahan|tips|cara|kenapa|gimana|bagaimana|bayangin|bayangkan|serius|jujur|gila|parah|masalah|pengalaman|pertama kali|belajar|gagal|sukses|uang|duit|bisnis|hidup|takut|nyesel|menyesal|harus|wajib|fakta|bahaya|solusi|intinya|kuncinya|percaya)\b").unwrap());
static EMOSI: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\b(so much|really|wow|omg|shocked|cry|angry|proud|happy|sad|funny|laugh|banget|sekali|sumpah|wah|astaga|anjir|kaget|nangis|marah|bangga|seneng|senang|sedih|lucu|ketawa|haha\w*)\b").unwrap());
static SAMBUNG: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(and|but|so|then|because|like|or|that|yeah|okay|ok|um|uh|dan|tapi|terus|trus|yang|karena|soalnya|jadinya|makanya|sama|atau|itu|nah itu|iya|he'?eh|oke|ok)\b").unwrap());
static UMUM: Lazy<HashSet<&'static str>> = Lazy::new(|| "yang dan atau tapi terus jadi karena kalau itu ini ada dengan untuk dari pada juga sudah udah belum akan bisa kita kamu saya aku gue lu mereka dia sama kayak gitu gini banget lagi aja doang nah iya oke apa gak nggak tidak enggak bukan sih kan dong deh lah punya sekarang waktu orang buat mau harus memang emang sebenarnya pertama seperti the a an and or but so to of in on for is are was were be been with that this it its you your we our they them he she his her i me my as at if not do does did have has had just like really very what when where which who will would can could about from into than then there their these those also only some more most much".split(' ').collect());
static DIGITS: Lazy<Regex> = Lazy::new(|| Regex::new(r"\d+").unwrap());

pub fn bare(w: &str) -> String {
    w.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}
fn count(text: &str, re: &Regex) -> f64 {
    re.find_iter(text).count() as f64
}

/// how "hooky" the opening sentence of a clip is
fn rate(t: &str) -> f64 {
    count(t, &PANCING) * 2.0 + count(t, &EMOSI) + if t.contains('?') { 2.0 } else { 0.0 } + if t.chars().any(|c| c.is_ascii_digit()) { 1.0 } else { 0.0 } - if SAMBUNG.is_match(t) { 2.0 } else { 0.0 }
}

struct Cand {
    a: usize,
    b: usize,
    score: f64,
}

pub fn pick_local(list: &[Sen], min: f64, max: f64, want: usize, all: bool, jenis: &str) -> Vec<Value> {
    let j = crate::jenis::get(jenis);
    let extra = |part: &[Sen], text: &str, minutes: f64| -> f64 {
        let mut x = 0.0;
        if let Some(w) = &j.words {
            x += count(text, w) * 2.2 / minutes * 0.5 + count(&part[0].text, w) * 1.2;
        }
        if j.laugh > 0.0 {
            x += part.iter().map(|s| s.laugh).sum::<f64>() * j.laugh / minutes.max(0.5) * 0.5;
        }
        if j.digits > 0.0 {
            x += count(text, &DIGITS) * j.digits / minutes * 0.3;
        }
        x
    };
    let spoken = list.iter().map(|s| s.e - s.s).sum::<f64>();
    let spoken = if spoken > 0.0 { spoken } else { 1.0 };
    let pace = list.iter().map(|s| s.text.split_whitespace().count() as f64).sum::<f64>() / spoken;
    let target = (min + max) / 2.0;
    let mut cands: Vec<Cand> = vec![];
    for a in 0..list.len() {
        let mut best: Option<Cand> = None;
        let mut b = a;
        while b < list.len() && list[b].e - list[a].s <= max {
            let dur = list[b].e - list[a].s;
            if dur < min {
                b += 1;
                continue;
            }
            let part = &list[a..=b];
            let text = part.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
            let words = text.split_whitespace().count() as f64;
            let minutes = dur / 60.0;
            let density = words / part.iter().map(|s| s.e - s.s).sum::<f64>().max(1.0) / pace;
            let mut score = rate(&list[a].text) * 1.5 + (count(&text, &PANCING) * 1.2 + count(&text, &EMOSI) * 0.6 + text.matches('?').count() as f64 * 0.8) / minutes * 0.5
                + density.min(1.3) * 2.0 - (dur - target).abs() / target + extra(part, &text, minutes);
            // ends cleanly: a full stop or a pause right after
            if list[b].text.ends_with(['.', '?', '!', '…']) {
                score += 1.5;
            }
            if b + 1 >= list.len() || list[b + 1].s - list[b].e > 0.6 {
                score += 1.0;
            }
            if a == 0 || list[a].s - list[a - 1].e > 0.6 {
                score += 1.0;
            }
            if best.as_ref().map_or(true, |x| score > x.score) {
                best = Some(Cand { a, b, score });
            }
            b += 1;
        }
        if let Some(x) = best {
            cands.push(x);
        }
    }
    cands.sort_by(|x, y| y.score.partial_cmp(&x.score).unwrap());
    let mut chosen: Vec<&Cand> = vec![];
    for c in &cands {
        if chosen.iter().any(|p| !(c.b < p.a || c.a > p.b)) {
            continue;
        }
        chosen.push(c);
        if !all && chosen.len() >= want {
            break;
        }
    }
    if chosen.is_empty() {
        return vec![];
    }
    let top = chosen[0].score;
    let low = cands.iter().map(|c| c.score).fold(f64::MAX, f64::min);
    chosen
        .iter()
        .map(|c| (c, (4.0 + 5.0 * (c.score - low) / (top - low).max(0.01)).round().clamp(1.0, 10.0)))
        .filter(|(_, n)| !all || *n >= 6.0)
        .map(|(c, n)| describe(list, c.a, c.b, n, j))
        .collect()
}

fn describe(list: &[Sen], a: usize, b: usize, nilai: f64, j: &crate::jenis::Jenis) -> Value {
    let part = &list[a..=b];
    let mut lead3: Vec<&Sen> = part.iter().take(3).collect();
    lead3.sort_by(|x, y| rate(&y.text).partial_cmp(&rate(&x.text)).unwrap());
    let lead = lead3[0];
    let lead_text = lead.text.replace('*', "");
    let words: Vec<String> = lead_text.split_whitespace().map(|w| w.trim_end_matches(['.', ',', '!', '?', '…']).to_string()).filter(|w| !w.is_empty()).collect();
    let at = words.iter().position(|w| PANCING.is_match(w)).map(|x| x as i64).unwrap_or(-1);
    let from = (at - 2).min(words.len() as i64 - 5).max(0) as usize;
    let mut hook: Vec<String> = words.iter().skip(from).take(5).cloned().collect();
    let at = if at < 0 {
        (0..hook.len()).fold(0, |best, i| if hook[i].chars().count() > hook[best].chars().count() { i } else { best })
    } else {
        (at as usize).saturating_sub(from)
    };
    if at < hook.len() {
        hook[at] = format!("*{}*", hook[at]);
    }
    let mut freq: HashMap<String, usize> = HashMap::new();
    let mut order: Vec<String> = vec![];
    for w in part.iter().flat_map(|s| s.text.split_whitespace()).map(bare) {
        if w.chars().count() > 3 && !UMUM.contains(w.as_str()) {
            if !freq.contains_key(&w) {
                order.push(w.clone());
            }
            *freq.entry(w).or_insert(0) += 1;
        }
    }
    order.sort_by(|x, y| freq[y].cmp(&freq[x]).then(y.chars().count().cmp(&x.chars().count())));
    let keywords: Vec<String> = order.into_iter().take(8).collect();
    let mut reasons: Vec<String> = vec![];
    let text = part.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
    if lead.text.contains('?') {
        reasons.push(tr!("opens with a question"));
    }
    if count(&text, &PANCING) > 0.0 {
        reasons.push(tr!("lots of hook words"));
    }
    if count(&text, &EMOSI) > 0.0 {
        reasons.push(tr!("emotional"));
    }
    if let Some(w) = &j.words {
        if count(&text, w) > 0.0 {
            reasons.insert(0, tr!("fits {0}", tr!(j.name).to_lowercase()));
        }
    }
    if j.laugh > 0.0 && part.iter().any(|s| s.laugh > 0.0) {
        reasons.insert(0, tr!("has laughter"));
    }
    let why = if reasons.is_empty() { tr!("complete, tight sentences") } else { reasons.join(", ") };
    json!({ "start": a, "end": b, "title": words.iter().take(7).cloned().collect::<Vec<_>>().join(" "), "hook": hook.join(" "), "keywords": keywords,
        "caption": lead_text, "hashtags": keywords.iter().take(5).collect::<Vec<_>>(), "score": nilai, "why": tr!("Scored without AI: {0}.", why) })
}
