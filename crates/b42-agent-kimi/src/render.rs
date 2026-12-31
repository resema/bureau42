//! `kimi -p --output-format stream-json` lines as readable lines (`b42 step follow`).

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
    if v.get("role").and_then(Value::as_str) != Some("assistant") {
        return vec![];
    }
    let mut out = Vec::new();
    if let Some(text) = v.get("content").and_then(Value::as_str).map(clip)
        && !text.is_empty()
    {
        out.push(text);
    }
    if let Some(calls) = v.get("tool_calls").and_then(Value::as_array) {
        for call in calls {
            let name = call
                .get("function")
                .and_then(|f| f.get("name"))
                .and_then(Value::as_str);
            let args = call
                .get("function")
                .and_then(|f| f.get("arguments"))
                .and_then(Value::as_str);
            if let (Some(name), Some(args)) = (name, args) {
                out.push(format!("> {name} {}", clip(args)));
            }
        }
    }
    out
}
