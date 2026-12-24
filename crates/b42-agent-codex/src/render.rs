//! `codex exec --json` lines as readable lines (`b42 step follow`).

use serde_json::Value;

const HINT_MAX: usize = 100;

fn clip(s: &str) -> String {
    let first = s.lines().next().unwrap_or("").trim();
    if first.chars().count() > HINT_MAX {
        let cut: String = first.chars().take(HINT_MAX).collect();
        format!("{cut}...")
    } else {
        first.to_owned()
    }
}

/// The readable lines of one line; empty for what is not worth showing.
pub fn render_line(line: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return vec![];
    };
    if v.get("type").and_then(Value::as_str) != Some("item.completed") {
        return vec![];
    }
    let Some(item) = v.get("item") else {
        return vec![];
    };
    let text = |k: &str| item.get(k).and_then(Value::as_str).map(clip);
    match item.get("type").and_then(Value::as_str) {
        Some("agent_message") => text("text").map(|t| vec![t]).unwrap_or_default(),
        Some("command_execution") => text("command")
            .map(|c| vec![format!("> {c}")])
            .unwrap_or_default(),
        _ => vec![],
    }
}
