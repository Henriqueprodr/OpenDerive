//! Use the person's own Claude subscription through their Claude Code login, the way T3 Code
//! does: OpenDerive never reads or stores credentials. It runs the installed `claude` CLI in headless
//! mode (`-p` with stream-json input/output); the CLI authenticates with the login the person
//! already made with `claude auth login`, and bills their Claude plan.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::Mutex;

/// One CLI request at a time: each request is a separate `claude` process.
static RUN_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub cli_path: Option<String>,
    pub version: String,
    pub logged_in: bool,
    pub auth_method: String,
    pub email: String,
    pub org: String,
    pub subscription: String,
    pub expires: String,
    pub error: String,
}

impl Status {
    pub fn ready(&self) -> bool {
        self.cli_path.is_some() && self.logged_in
    }
    pub fn plan_label(&self) -> String {
        if !self.subscription.is_empty() {
            let mut s = self.subscription.clone();
            if let Some(f) = s.get_mut(0..1) {
                f.make_ascii_uppercase();
            }
            format!("Claude {s}")
        } else if self.auth_method == "claude.ai" {
            "Claude subscription".into()
        } else if !self.auth_method.is_empty() {
            format!("Claude ({})", self.auth_method)
        } else {
            "Claude".into()
        }
    }
}

/// Where the `claude` CLI lives: PATH first, then the usual install folders.
pub fn find_cli() -> Option<String> {
    if let Some(p) = crate::model::env_var("CLAUDE_PATH") {
        if std::path::Path::new(&p).exists() {
            return Some(p);
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let mut candidates: Vec<String> = std::env::var("PATH").unwrap_or_default().split(':').filter(|d| !d.is_empty()).map(|d| format!("{d}/claude")).collect();
    candidates.extend([
        format!("{home}/.local/bin/claude"),
        format!("{home}/.claude/local/claude"),
        "/opt/homebrew/bin/claude".into(),
        "/usr/local/bin/claude".into(),
        format!("{home}/.npm-global/bin/claude"),
        format!("{home}/.bun/bin/claude"),
    ]);
    candidates.into_iter().find(|c| std::path::Path::new(c).is_file())
}

/// `claude --version` and `claude auth status --json`.
pub fn status() -> Status {
    let mut st = Status::default();
    let Some(cli) = find_cli() else {
        st.error = "Claude Code isn't installed. Install it from claude.com/code, then run `claude auth login`.".into();
        return st;
    };
    st.cli_path = Some(cli.clone());
    if let Ok(o) = Command::new(&cli).arg("--version").stdin(Stdio::null()).output() {
        st.version = String::from_utf8_lossy(&o.stdout).trim().to_string();
    }
    match Command::new(&cli).args(["auth", "status", "--json"]).stdin(Stdio::null()).output() {
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout);
            match serde_json::from_str::<Value>(text.trim()) {
                Ok(v) => {
                    st.logged_in = v["loggedIn"].as_bool().unwrap_or(false);
                    st.auth_method = v["authMethod"].as_str().unwrap_or("").into();
                    st.email = v["email"].as_str().unwrap_or("").into();
                    st.org = v["orgName"].as_str().unwrap_or("").into();
                    st.subscription = v["subscriptionType"].as_str().or(v["subscription"].as_str()).unwrap_or("").into();
                    st.expires = v["loginExpiresAt"].as_str().unwrap_or("").chars().take(10).collect();
                    if !st.logged_in {
                        st.error = "Claude Code is installed but not signed in. Run `claude auth login`.".into();
                    }
                }
                Err(_) => st.error = format!("Couldn't read `claude auth status`: {}", String::from_utf8_lossy(&o.stderr).trim()),
            }
        }
        Err(e) => st.error = format!("Couldn't run Claude Code: {e}"),
    }
    st
}

/// Open Terminal running `claude auth login` so the person can sign in in their browser.
pub fn open_login_terminal() {
    let cli = find_cli().unwrap_or_else(|| "claude".into());
    let script = format!("tell application \"Terminal\" to do script \"'{}' auth login\"\ntell application \"Terminal\" to activate", cli.replace('\'', ""));
    let _ = Command::new("osascript").arg("-e").arg(script).spawn();
}

/// Send one user turn (content blocks: text and base64 images, Messages-API shape) through the
/// CLI and return the final text. No tools, no session saved, no MCP servers, one turn.
pub fn run(model: &str, system: &str, content: Value) -> Result<String, String> {
    let _guard = RUN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let cli = find_cli().ok_or("Claude Code isn't installed (no `claude` command found).")?;
    let workdir = std::env::temp_dir().join("openderive-claude");
    let _ = std::fs::create_dir_all(&workdir);
    let mut cmd = Command::new(&cli);
    cmd.current_dir(&workdir)
        .args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"])
        .args(["--system-prompt", system])
        .args(["--disallowed-tools", "Bash Edit Write Read Glob Grep WebFetch WebSearch Task NotebookEdit TodoWrite"])
        .args(["--strict-mcp-config", "--no-session-persistence", "--max-turns", "1"]);
    if !model.trim().is_empty() {
        cmd.args(["--model", model.trim()]);
    }
    // the subscription login must be used, not a stray API key in the environment
    cmd.env_remove("ANTHROPIC_API_KEY");
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Couldn't start Claude Code: {e}"))?;
    let msg = json!({"type": "user", "message": {"role": "user", "content": content}});
    {
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        writeln!(stdin, "{msg}").map_err(|e| e.to_string())?;
    } // closing stdin ends the turn
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let mut result: Option<Result<String, String>> = None;
    let mut assistant_text = String::new();
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        match v["type"].as_str() {
            Some("assistant") => {
                if let Some(blocks) = v["message"]["content"].as_array() {
                    for b in blocks {
                        if let Some(t) = b["text"].as_str() {
                            assistant_text.push_str(t);
                        }
                    }
                }
            }
            Some("result") => {
                let is_err = v["is_error"].as_bool().unwrap_or(false) || v["subtype"].as_str().map(|s| s != "success").unwrap_or(false);
                let text = v["result"].as_str().map(|s| s.to_string()).unwrap_or_else(|| assistant_text.clone());
                result = Some(if is_err { Err(format!("Claude Code: {}", if text.is_empty() { v["subtype"].as_str().unwrap_or("error").to_string() } else { text })) } else { Ok(text) });
            }
            _ => {}
        }
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    match result {
        Some(r) => r,
        None if !assistant_text.is_empty() => Ok(assistant_text),
        None => Err(format!("Claude Code gave no answer: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("").trim())),
    }
}
