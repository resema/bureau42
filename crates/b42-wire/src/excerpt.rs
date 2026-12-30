//! The part of a failed CI log that says why the job failed. Later steps still
//! print after an error, so the end of the log alone can miss it (#224).

use b42_bug::prompts::tail;

/// Lines kept before and after a line that names a cause.
const BEFORE: usize = 2;
const AFTER: usize = 6;
/// Below what `tail` keeps, so a note put in front of the excerpt does not push
/// its first errors out again.
const MAX_LINES: usize = 150;
/// Stands for lines left out.
const GAP: &str = "[...]";

/// `line` without ANSI escape sequences.
fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
        } else if chars.next() == Some('[') {
            // Parameters, then one final byte.
            chars.find(|c| ('@'..='~').contains(c));
        }
    }
    out
}

/// What the job printed: `line` without the job, step and time columns of
/// `gh run view --log-failed`.
fn message(line: &str) -> &str {
    let rest = line.splitn(3, '\t').nth(2).unwrap_or(line);
    let rest = rest.trim_start_matches('\u{feff}');
    match rest.split_once(' ') {
        Some((time, message)) if time.contains('T') && time.ends_with('Z') => message,
        _ => rest,
    }
}

fn names_a_cause(message: &str) -> bool {
    let start = message.trim_start();
    ["error:", "error[E", "##[error]", "failures:"]
        .iter()
        .any(|p| start.starts_with(p))
        || ["panicked at", "FAILED", "FAIL ["]
            .iter()
            .any(|p| message.contains(p))
}

/// The lines of `log` that name a cause, each with its context, in the order of
/// the log; the first ones when there are too many. The log's tail when no line
/// names one.
pub fn excerpt(log: &str) -> String {
    let lines: Vec<String> = log.lines().map(plain).collect();
    let mut keep = vec![false; lines.len()];
    let mut in_failures = false;
    for (i, line) in lines.iter().enumerate() {
        let m = message(line);
        // The names under `failures:` are indented; keep all of them.
        in_failures &= m.starts_with("    ");
        if in_failures {
            keep[i] = true;
        }
        if names_a_cause(m) {
            let to = lines.len().min(i + AFTER + 1);
            keep[i.saturating_sub(BEFORE)..to].fill(true);
            in_failures |= m.trim() == "failures:";
        }
    }
    let mut out: Vec<&str> = Vec::new();
    let mut next = 0;
    for (i, line) in lines.iter().enumerate().filter(|(i, _)| keep[*i]) {
        if i > next {
            out.push(GAP);
        }
        out.push(line);
        next = i + 1;
    }
    if out.is_empty() {
        return tail(&lines.join("\n"));
    }
    if next < lines.len() {
        out.push(GAP);
    }
    if out.len() > MAX_LINES {
        out.truncate(MAX_LINES - 1);
        out.push(GAP);
    }
    out.join("\n")
}
