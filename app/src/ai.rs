//! Optional cloud intelligence with the person's own Claude API key: tutor-recognize (image of
//! a stroke group -> verdict JSON), chat (notes Q&A with citations), practice-generate
//! (problems JSON) and page-auto-title.
//! Runs on a background thread; results come back through a channel.

use serde_json::{Value, json};
use std::sync::mpsc::Sender;

pub enum AiResult {
    Recognized { page_id: u64, group_key: String, value: Value },
    Chat { text: String },
    Practice { problems: Vec<crate::practice::Problem> },
    Title { page_id: u64, title: String },
    Error(String),
}

const API: &str = "https://api.anthropic.com/v1/messages";

/// Which Claude to use: the person's subscription through Claude Code, or an API key.
#[derive(Clone, Debug)]
pub struct Cfg {
    pub provider: String,
    pub key: String,
    pub model: String,
}

fn call(cfg: &Cfg, system: &str, content: Value, max_tokens: u32) -> Result<String, String> {
    if cfg.provider == "claude_code" {
        return crate::claude_cli::run(&cfg.model, system, content);
    }
    if cfg.provider == "chatgpt" {
        return crate::codex_cli::run(&cfg.model, system, content);
    }
    let (key, model) = (cfg.key.as_str(), cfg.model.as_str());
    let body = json!({
        "model": model,
        "max_tokens": max_tokens,
        "system": system,
        "messages": [{"role": "user", "content": content}],
    });
    let mut resp = ureq::post(API)
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .send_json(&body)
        .map_err(|e| format!("Claude request failed: {e}"))?;
    let v: Value = resp.body_mut().read_json().map_err(|e| format!("Bad reply: {e}"))?;
    let text = v["content"].as_array().map(|a| a.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("")).unwrap_or_default();
    if text.is_empty() {
        return Err(format!("Empty reply: {}", v["error"]["message"].as_str().unwrap_or("unknown error")));
    }
    Ok(text)
}

fn extract_json(s: &str) -> Option<Value> {
    let a = s.find(['{', '['])?;
    let b = s.rfind(['}', ']'])?;
    serde_json::from_str(&s[a..=b]).ok()
}

pub const TUTOR_SYSTEM: &str = "You are a patient maths tutor reading a student's handwritten line of working. \
Reply with JSON only: {\"description\": string, \"latex\": string, \"transcription\": string (plain text maths such as 4x+6=26), \
\"correct\": true|false|null (null if incomplete), \"domain\": one of arithmetic|algebra|calculus|geometry|trigonometry|physics|other, \
\"error_nature\": slip|procedural|conceptual|null, \"hint\": a short question that nudges without giving the answer, or null, \
\"explanation\": string|null, \"next_steps\": string|null}. Judge the newest line against the earlier lines given as context. Stay silent (hint null) when correct.";

pub fn recognize(tx: Sender<AiResult>, cfg: Cfg, page_id: u64, group_key: String, png: Vec<u8>, context: Vec<String>) {
    std::thread::spawn(move || {
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        let ctx = if context.is_empty() { "(no earlier lines)".to_string() } else { context.join("\n") };
        let content = json!([
            {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": b64}},
            {"type": "text", "text": format!("Earlier lines on the page:\n{ctx}\n\nRead the handwriting in the image (the newest line) and judge it.")}
        ]);
        match call(&cfg, TUTOR_SYSTEM, content, 800) {
            Ok(t) => match extract_json(&t) {
                Some(v) => {
                    let _ = tx.send(AiResult::Recognized { page_id, group_key, value: v });
                }
                None => {
                    let _ = tx.send(AiResult::Error("Claude's reading couldn't be parsed".into()));
                }
            },
            Err(e) => {
                let _ = tx.send(AiResult::Error(e));
            }
        }
    });
}

pub fn chat(tx: Sender<AiResult>, cfg: Cfg, question: String, passages: Vec<(String, String)>) {
    std::thread::spawn(move || {
        let mut ctx = String::new();
        for (i, (title, text)) in passages.iter().enumerate() {
            ctx.push_str(&format!("[{}] {}\n{}\n\n", i + 1, title, text.chars().take(1500).collect::<String>()));
        }
        let system = "You answer questions about the student's own notes. Use the numbered notes, cite them like [1], and say so when the notes don't cover it. Keep answers short and clear.";
        let content = json!([{"type": "text", "text": format!("Notes:\n{ctx}\nQuestion: {question}")}]);
        let r = match call(&cfg, system, content, 900) {
            Ok(t) => AiResult::Chat { text: t },
            Err(e) => AiResult::Error(e),
        };
        let _ = tx.send(r);
    });
}

pub fn practice(tx: Sender<AiResult>, cfg: Cfg, notes: String, req_desc: String) {
    std::thread::spawn(move || {
        let system = "You write practice exam questions from a student's notes. Reply with JSON only: an array of objects \
{\"topic\": string, \"kind\": short-answer|multiple-choice|multi-select|true-false|fill-in-blank, \"question\": string, \"options\": [string], \
\"answer\": string, \"correct_options\": [index], \"solution\": [string steps], \"marks\": integer}. Use plain-text maths (x^2, sqrt(x)).";
        let content = json!([{"type": "text", "text": format!("Notes:\n{}\n\nRequest: {req_desc}", notes.chars().take(12000).collect::<String>())}]);
        let r = match call(&cfg, system, content, 4000) {
            Ok(t) => match extract_json(&t).and_then(|v| serde_json::from_value::<Vec<crate::practice::Problem>>(v).ok()) {
                Some(problems) if !problems.is_empty() => AiResult::Practice { problems },
                _ => AiResult::Error("No problems returned".into()),
            },
            Err(e) => AiResult::Error(e),
        };
        let _ = tx.send(r);
    });
}

pub fn auto_title(tx: Sender<AiResult>, cfg: Cfg, page_id: u64, snippets: String, section: String) {
    std::thread::spawn(move || {
        let system = "Give a short title (2-5 words, no quotes) for a page of study notes.";
        let content = json!([{"type": "text", "text": format!("Section: {section}\nPage content:\n{}", snippets.chars().take(3000).collect::<String>())}]);
        if let Ok(t) = call(&cfg, system, content, 30) {
            let _ = tx.send(AiResult::Title { page_id, title: t.trim().trim_matches('"').to_string() });
        }
    });
}

/// Offline auto-title (page-auto-title stand-in): the strongest topic phrase in the page text.
pub fn offline_title(text: &str) -> Option<String> {
    let first = text.lines().map(|l| l.trim()).find(|l| l.len() > 3 && l.len() < 48 && l.chars().any(|c| c.is_alphabetic()))?;
    let concepts = crate::search::concepts_of(text);
    if let Some((c, _)) = concepts.first() {
        let mut t = c.to_string();
        if let Some(s) = t.get_mut(0..1) {
            s.make_ascii_uppercase();
        }
        if first.split_whitespace().count() > 6 {
            return Some(t);
        }
    }
    Some(first.chars().take(40).collect())
}
