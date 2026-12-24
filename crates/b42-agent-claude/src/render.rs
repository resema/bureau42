//! Claude's stream-json and session lines as readable lines (`b42 step follow`).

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

/// The one input field worth showing next to a tool name.
fn tool_hint(input: &Value) -> String {
    for key in ["command", "file_path", "path", "pattern", "description"] {
        if let Some(s) = input.get(key).and_then(Value::as_str) {
            return clip(s);
        }
    }
    String::new()
}

/// The readable lines of one transcript line; empty for what is not worth
/// showing (tool results, thinking, usage, malformed lines).
pub fn render_line(line: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return vec![];
    };
    match v["type"].as_str() {
        Some("system") if v["subtype"].as_str() == Some("init") => {
            vec![format!(
                "== session started ({})",
                v["model"].as_str().unwrap_or("?")
            )]
        }
        Some("assistant") => {
            let mut out = Vec::new();
            for block in v["message"]["content"].as_array().into_iter().flatten() {
                match block["type"].as_str() {
                    Some("text") => {
                        for (i, l) in block["text"].as_str().unwrap_or("").lines().enumerate() {
                            if l.trim().is_empty() {
                                continue;
                            }
                            out.push(format!("{} {l}", if i == 0 { ">" } else { " " }));
                        }
                    }
                    Some("tool_use") => {
                        let name = block["name"].as_str().unwrap_or("?");
                        let hint = tool_hint(&block["input"]);
                        out.push(if hint.is_empty() {
                            format!("-> {name}")
                        } else {
                            format!("-> {name}  {hint}")
                        });
                    }
                    _ => {}
                }
            }
            out
        }
        // Session JSONL (interactive runs): what was typed, one line.
        Some("user") => crate::session::user_text(&v)
            .map(|t| vec![format!("< {}", clip(&t))])
            .unwrap_or_default(),
        Some("result") => {
            let ok = !v["is_error"].as_bool().unwrap_or(false);
            vec![format!(
                "== agent finished: {}",
                v["subtype"]
                    .as_str()
                    .unwrap_or(if ok { "success" } else { "error" })
            )]
        }
        _ => vec![],
    }
}
