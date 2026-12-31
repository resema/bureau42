//! Text output of `list` and `batch`.

use crate::store::Item;
use std::collections::BTreeMap;

pub fn list_line(i: &Item) -> String {
    let line = format!("#{} [{}] {} {}", i.id, i.kind, i.subject, i.title);
    match &i.author {
        Some(author) => format!("{line} (answered by {author})"),
        None => line,
    }
}

/// The open items as one Markdown summary, grouped by subject; `pause` is a
/// line above them.
pub fn batch(items: &[Item], pause: Option<&str>) -> String {
    let mut out = format!("# Inbox: {} open\n", items.len());
    if let Some(line) = pause {
        out.push_str(&format!("\n{line}\n"));
    }
    let mut groups: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
    for i in items {
        groups.entry(i.subject.as_str()).or_default().push(i);
    }
    for (subject, group) in groups {
        out.push_str(&format!("\n## {subject}\n"));
        for i in group {
            out.push_str(&format!("- #{} [{}] {}", i.id, i.kind, i.title));
            if !i.options.is_empty() {
                out.push_str(&format!(" — {}", i.options.join(" | ")));
            }
            out.push('\n');
        }
    }
    out
}
