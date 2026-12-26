//! Interactive runs (ADR-0009): Claude writes its session JSONL under the mounted HOME; the
//! runner tails it instead of stdout.

use serde_json::Value;
use std::path::{Path, PathBuf};

/// The first `<session-id>.jsonl` under `<home>/.claude/projects/`.
/// ASSUMPTION: Claude names the project dir after the cwd (`/work` -> `-work`); the lookup does
/// not depend on it.
pub fn find_session_file(home_dir: &Path, session_id: &str) -> Option<PathBuf> {
    let name = format!("{session_id}.jsonl");
    let projects = Path::new(".claude/projects");
    let mut dirs: Vec<String> = b42_confined::list(home_dir, projects)
        .ok()?
        .into_iter()
        .filter(|(_, kind)| kind.is_dir())
        .map(|(name, _)| name)
        .collect();
    dirs.sort();
    dirs.into_iter()
        .map(|d| projects.join(d).join(&name))
        // No symlink on the way: the agent writes the home (SYS-61).
        .find(|rel| b42_confined::open(home_dir, rel).is_ok())
        .map(|rel| home_dir.join(rel))
}

/// What the decoder learns from session lines: whether the last turn ended and what the owner
/// typed.
#[derive(Debug, Default)]
pub struct SessionState {
    users_seen: u32,
}

/// What one session line says about the session.
#[derive(Debug, Default, PartialEq)]
pub struct SessionLine {
    /// `Some(true)`: an assistant entry with `stop_reason` `end_turn`. `Some(false)`: other
    /// assistant or user entries. `None`: not a session entry.
    pub turn_ended: Option<bool>,
    /// The plain text of a typed entry (SYS-9 A: input of the next run).
    pub typed_text: Option<String>,
}

impl SessionState {
    /// Feed one parsed line.
    pub fn feed(&mut self, v: &Value) -> SessionLine {
        match v["type"].as_str() {
            Some("assistant") => SessionLine {
                turn_ended: Some(v["message"]["stop_reason"].as_str() == Some("end_turn")),
                typed_text: None,
            },
            Some("user") => {
                let mut line = SessionLine {
                    turn_ended: Some(false),
                    typed_text: None,
                };
                if v["isMeta"].as_bool() == Some(true) {
                    return line;
                }
                self.users_seen += 1;
                // The first user entry is the prompt the runner passed.
                if self.users_seen == 1 || !is_plain_text(&v["message"]["content"]) {
                    return line;
                }
                line.typed_text = user_text(v);
                line
            }
            _ => SessionLine::default(),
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
