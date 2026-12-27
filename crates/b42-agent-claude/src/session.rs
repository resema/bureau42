//! Interactive runs (ADR-0009): Claude writes its session JSONL under the mounted HOME; the
//! runner tails it instead of stdout.

use serde_json::Value;
use std::collections::HashSet;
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

/// What the decoder learns from session lines: whether the last turn ended, what the owner
/// typed and which background commands started or ended.
#[derive(Debug, Default)]
pub struct SessionState {
    users_seen: u32,
    /// Background tasks seen to end. Claude can write a quick command's end before its start.
    ended: HashSet<String>,
}

/// What one session line says about the session.
#[derive(Debug, Default, PartialEq)]
pub struct SessionLine {
    /// `Some(true)`: an assistant entry with `stop_reason` `end_turn`. `Some(false)`: other
    /// assistant or user entries. `None`: not a session entry.
    pub turn_ended: Option<bool>,
    /// The plain text of a typed entry (SYS-9 A: input of the next run).
    pub typed_text: Option<String>,
    /// The id of a command this line says now runs in the background.
    pub background_started: Option<String>,
    /// The ids of background commands this line says are over.
    pub background_ended: Vec<String>,
}

impl SessionState {
    /// Feed one parsed line.
    pub fn feed(&mut self, v: &Value) -> SessionLine {
        let background_ended = ended_tasks(v);
        self.ended.extend(background_ended.iter().cloned());
        let background_started = v["toolUseResult"]["backgroundTaskId"]
            .as_str()
            .filter(|id| !self.ended.contains(*id))
            .map(str::to_owned);
        SessionLine {
            background_started,
            background_ended,
            ..self.entry(v)
        }
    }

    fn entry(&mut self, v: &Value) -> SessionLine {
        match v["type"].as_str() {
            Some("assistant") => SessionLine {
                turn_ended: Some(v["message"]["stop_reason"].as_str() == Some("end_turn")),
                ..Default::default()
            },
            Some("user") => {
                let mut line = SessionLine {
                    turn_ended: Some(false),
                    ..Default::default()
                };
                // Claude's own notice about a background task is not typed by the owner.
                if v["isMeta"].as_bool() == Some(true) || is_task_notification(v) {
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

fn is_task_notification(v: &Value) -> bool {
    v["origin"]["kind"].as_str() == Some("task-notification")
}

/// The background tasks a line reports as over. A command that ends while the agent is idle
/// is reported in a `user` entry, one that ends during a turn in a `queue-operation` and an
/// `attachment`. One the agent stopped, or read the output of, shows in that tool's result.
fn ended_tasks(v: &Value) -> Vec<String> {
    let notice = match v["type"].as_str() {
        Some("user") if is_task_notification(v) => v["message"]["content"].as_str(),
        Some("queue-operation") => v["content"].as_str(),
        Some("attachment") if v["attachment"]["commandMode"] == "task-notification" => {
            v["attachment"]["prompt"].as_str()
        }
        _ => None,
    };
    if let Some(text) = notice {
        // A notice without a status reports progress, not the end.
        return text
            .split("<task-notification>")
            .skip(1)
            .filter(|n| n.contains("<status>"))
            .filter_map(|n| n.split_once("<task-id>")?.1.split_once("</task-id>"))
            .map(|(id, _)| id.to_owned())
            .collect();
    }
    let result = &v["toolUseResult"];
    // ASSUMPTION: the shape of an output read; the shape of a stop was seen in a session.
    let read = &result["task"];
    let over = if result["task_type"].is_string() {
        result["task_id"].as_str()
    } else if matches!(
        read["status"].as_str(),
        Some("completed" | "failed" | "killed")
    ) {
        read["task_id"].as_str()
    } else {
        None
    };
    over.map(str::to_owned).into_iter().collect()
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
