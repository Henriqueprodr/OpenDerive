//! Use the person's ChatGPT plan through their Codex CLI login, the same way T3 Code does for
//! Codex: OpenDerive never reads or stores credentials. It runs the installed `codex` command in
//! one-shot mode (`codex exec`), which authenticates with the login made by `codex login` and
//! bills the person's ChatGPT plan. Handwriting images are passed with `--image`.

use serde_json::Value;
use std::process::{Command, Stdio};
use std::sync::Mutex;

static RUN_LOCK: Mutex<()> = Mutex::new(());

/// Used when Codex's model list can't be read.
pub const DEFAULT_MODEL: &str = "gpt-5.6-terra";

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub cli_path: Option<String>,
    pub version: String,
    pub logged_in: bool,
    /// e.g. "ChatGPT" or "API key"
    pub method: String,
    pub error: String,
}

impl Status {
    pub fn ready(&self) -> bool {
        self.cli_path.is_some() && self.logged_in
    }
}

pub fn find_cli() -> Option<String> {
    if let Some(p) = crate::model::env_var("CODEX_PATH") {
        if std::path::Path::new(&p).is_file() {
            return Some(p);
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let mut c: Vec<String> = std::env::var("PATH").unwrap_or_default().split(':').filter(|d| !d.is_empty()).map(|d| format!("{d}/codex")).collect();
    c.extend([format!("{home}/.local/bin/codex"), "/opt/homebrew/bin/codex".into(), "/usr/local/bin/codex".into(), format!("{home}/.npm-global/bin/codex"), format!("{home}/.bun/bin/codex")]);
    c.into_iter().find(|p| std::path::Path::new(p).is_file())
}

/// `codex --version` and `codex login status` ("Logged in using ChatGPT").
pub fn status() -> Status {
    let mut st = Status::default();
    let Some(cli) = find_cli() else {
        st.error = "Codex isn't installed. Install it from openai.com/codex, then sign in.".into();
        return st;
    };
    st.cli_path = Some(cli.clone());
    if let Ok(o) = Command::new(&cli).arg("--version").stdin(Stdio::null()).output() {
        st.version = String::from_utf8_lossy(&o.stdout).trim().to_string();
    }
    match Command::new(&cli).args(["login", "status"]).stdin(Stdio::null()).output() {
        Ok(o) => {
            let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            let line = text.lines().find(|l| l.to_lowercase().contains("logged in")).unwrap_or("").trim().to_string();
            st.logged_in = o.status.success() && line.to_lowercase().starts_with("logged in");
            st.method = line.split("using").nth(1).map(|s| s.trim().to_string()).unwrap_or_default();
            if !st.logged_in {
                st.error = "Codex is installed but not signed in.".into();
            }
        }
        Err(e) => st.error = format!("Couldn't run Codex: {e}"),
    }
    st
}

/// Models Codex offers to this account, from its own cache (~/.codex/models_cache.json).
pub fn models() -> Vec<String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut out: Vec<String> = std::fs::read_to_string(format!("{home}/.codex/models_cache.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .map(|v| {
            let mut slugs = vec![];
            collect_slugs(&v, &mut slugs);
            slugs
        })
        .unwrap_or_default();
    out.retain(|s| !s.contains("auto-review") && !s.contains("reserve"));
    out.dedup();
    if out.is_empty() {
        out.push(DEFAULT_MODEL.into());
    }
    out
}

fn collect_slugs(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            if let Some(Value::String(s)) = m.get("slug") {
                if !out.contains(s) {
                    out.push(s.clone());
                }
            }
            for x in m.values() {
                collect_slugs(x, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_slugs(x, out)),
        _ => {}
    }
}

/// Open Terminal running `codex login` (sign-in happens in the browser).
pub fn open_login_terminal() {
    let cli = find_cli().unwrap_or_else(|| "codex".into());
    let script = format!("tell application \"Terminal\" to do script \"'{}' login\"\ntell application \"Terminal\" to activate", cli.replace('\'', ""));
    let _ = Command::new("osascript").arg("-e").arg(script).spawn();
}

/// One request: Messages-API-shaped content blocks (text and base64 PNG images) become a prompt
/// plus `--image` files. Read-only sandbox, nothing saved, answer read from `-o`.
pub fn run(model: &str, system: &str, content: Value) -> Result<String, String> {
    use base64::Engine;
    let _guard = RUN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let cli = find_cli().ok_or("Codex isn't installed (no `codex` command found).")?;
    let dir = std::env::temp_dir().join(format!("openderive-codex-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut text = String::new();
    let mut images = vec![];
    for (i, b) in content.as_array().cloned().unwrap_or_default().iter().enumerate() {
        match b["type"].as_str() {
            Some("text") => {
                text.push_str(b["text"].as_str().unwrap_or(""));
                text.push('\n');
            }
            Some("image") => {
                if let Some(data) = b["source"]["data"].as_str() {
                    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| e.to_string())?;
                    let p = dir.join(format!("ink-{i}.png"));
                    std::fs::write(&p, bytes).map_err(|e| e.to_string())?;
                    images.push(p);
                }
            }
            _ => {}
        }
    }
    let prompt = format!("{system}\n\n{text}\nAnswer directly; don't run commands or edit files.");
    let out_file = dir.join("answer.txt");
    let _ = std::fs::write(&out_file, "");
    let mut cmd = Command::new(&cli);
    cmd.current_dir(&dir).args(["exec", "--skip-git-repo-check", "--ephemeral", "-s", "read-only", "-C"]).arg(&dir).arg("-o").arg(&out_file);
    if !model.trim().is_empty() {
        cmd.args(["-m", model.trim()]);
    }
    for p in &images {
        cmd.arg("-i").arg(p);
    }
    cmd.arg(prompt);
    // the ChatGPT login must be used, not a stray API key in the environment
    cmd.env_remove("OPENAI_API_KEY");
    let out = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).output().map_err(|e| format!("Couldn't start Codex: {e}"))?;
    let answer = std::fs::read_to_string(&out_file).unwrap_or_default();
    for p in &images {
        let _ = std::fs::remove_file(p);
    }
    if out.status.success() && !answer.trim().is_empty() {
        return Ok(answer.trim().to_string());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let msg = err.lines().filter_map(|l| l.split("\"message\":\"").nth(1).and_then(|s| s.split('"').next())).last().map(|s| s.to_string()).unwrap_or_else(|| err.lines().last().unwrap_or("no answer").trim().to_string());
    Err(format!("Codex: {msg}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn slugs_from_cache_shape() {
        let v = serde_json::json!({"models": [{"slug": "gpt-5.6-terra"}, {"slug": "codex-auto-review"}, {"slug": "gpt-5.6-luna"}]});
        let mut out = vec![];
        super::collect_slugs(&v, &mut out);
        assert_eq!(out, ["gpt-5.6-terra", "codex-auto-review", "gpt-5.6-luna"]);
    }
}
