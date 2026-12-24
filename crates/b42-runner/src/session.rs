//! Interactive runs (ADR-0009): Claude writes its session JSONL under the mounted HOME; the
//! runner tails it instead of stdout.

use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The first `<session-id>.jsonl` under `<home>/.claude/projects/`.
/// ASSUMPTION: Claude names the project dir after the cwd (`/work` -> `-work`); the lookup does
/// not depend on it.
pub fn find_session_file(home_dir: &Path, session_id: &str) -> Option<PathBuf> {
    let name = format!("{session_id}.jsonl");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(home_dir.join(".claude/projects"))
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.into_iter()
        .map(|d| d.join(&name))
        .find(|f| f.is_file())
}

/// Reads the complete new lines of the session file on each poll.
pub struct SessionTail {
    home_dir: PathBuf,
    session_id: String,
    path: Option<PathBuf>,
    offset: u64,
    partial: String,
}

impl SessionTail {
    pub fn new(home_dir: &Path, session_id: &str) -> Self {
        SessionTail {
            home_dir: home_dir.to_owned(),
            session_id: session_id.to_owned(),
            path: None,
            offset: 0,
            partial: String::new(),
        }
    }

    pub fn poll(&mut self) -> std::io::Result<Vec<String>> {
        if self.path.is_none() {
            self.path = find_session_file(&self.home_dir, &self.session_id);
        }
        let Some(path) = &self.path else {
            return Ok(vec![]);
        };
        let mut f = std::fs::File::open(path)?;
        f.seek(SeekFrom::Start(self.offset))?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)?;
        self.offset += buf.len() as u64;
        self.partial.push_str(&String::from_utf8_lossy(&buf));
        let mut out = Vec::new();
        while let Some(i) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=i).collect();
            let line = line.trim_end();
            if !line.is_empty() {
                out.push(line.to_owned());
            }
        }
        Ok(out)
    }
}

/// What the runner learns from session lines.
#[derive(Debug, Default)]
pub struct SessionState {
    /// The last assistant/user entry is an assistant entry with `stop_reason` `end_turn`.
    pub turn_ended: bool,
    /// The owner typed (a plain-text `user` entry after the first prompt).
    pub typed: bool,
    /// The plain text of each typed entry, in order (SYS-9 A: input of the next run).
    pub typed_text: Vec<String>,
    users_seen: u32,
}

impl SessionState {
    /// Feed one line; returns true when this line is the first sign that the owner typed.
    pub fn feed(&mut self, line: &str) -> bool {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        match v["type"].as_str() {
            Some("assistant") => {
                self.turn_ended = v["message"]["stop_reason"].as_str() == Some("end_turn");
                false
            }
            Some("user") => {
                self.turn_ended = false;
                if v["isMeta"].as_bool() == Some(true) {
                    return false;
                }
                self.users_seen += 1;
                // The first user entry is the prompt the runner passed.
                if self.users_seen == 1 || !is_plain_text(&v["message"]["content"]) {
                    return false;
                }
                if let Some(t) = user_text(&v) {
                    self.typed_text.push(t);
                }
                !std::mem::replace(&mut self.typed, true)
            }
            _ => false,
        }
    }
}

fn is_plain_text(content: &Value) -> bool {
    match content {
        Value::String(s) => !s.trim().is_empty(),
        Value::Array(a) => !a.is_empty() && a.iter().all(|b| b["type"].as_str() == Some("text")),
        _ => false,
    }
}

/// The text of a plain `user` entry, for the pane renderer.
pub fn user_text(v: &Value) -> Option<String> {
    let c = &v["message"]["content"];
    if !is_plain_text(c) {
        return None;
    }
    Some(match c {
        Value::String(s) => s.clone(),
        _ => c
            .as_array()?
            .iter()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    })
}
