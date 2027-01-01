//! The tokens of a run from Codex's session file,
//! `$HOME/.codex/sessions/<year>/<month>/<day>/rollout-<time>-<thread id>.jsonl` (#403): a run
//! that fails reports none on stdout. Seen with `codex` 0.180.0.
//!
//! The agent can write the home: no link is followed, and what is listed and read is bounded.

use b42_agent::Usage;
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const SESSIONS: &str = ".codex/sessions";
/// Year, month and day.
const LEVELS: usize = 3;
/// The most directories looked into on one level, the latest names first.
const MAX_DIRS: usize = 64;
/// The most of the file that is read, from its end.
const TAIL_BYTES: u64 = 4 * 1024 * 1024;
/// The most a token count is taken as, so that no made-up number overflows the records.
const MAX_TOKENS: u64 = u32::MAX as u64;

/// The run's tokens as the last `token_count` line of the thread's file counts them.
pub(crate) fn usage(home: &Path, thread_id: &str) -> Option<Usage> {
    let suffix = format!("-{thread_id}.jsonl");
    let mut dirs = vec![PathBuf::from(SESSIONS)];
    for _ in 0..LEVELS {
        let mut below: Vec<PathBuf> = dirs
            .iter()
            .flat_map(|dir| names(home, dir).into_iter().map(|n| dir.join(n)))
            .collect();
        below.sort_by(|a, b| b.cmp(a));
        below.truncate(MAX_DIRS);
        dirs = below;
    }
    let file = dirs.iter().find_map(|dir| {
        names(home, dir)
            .into_iter()
            .find(|n| n.starts_with("rollout-") && n.ends_with(&suffix))
            .map(|n| dir.join(n))
    })?;
    last_count(&tail(home, &file)?)
}

/// The names in `dir`; none when it is not a directory.
fn names(home: &Path, dir: &Path) -> Vec<String> {
    b42_confined::list(home, dir)
        .map(|entries| entries.into_iter().map(|(name, _)| name).collect())
        .unwrap_or_default()
}

fn tail(home: &Path, rel: &Path) -> Option<Vec<u8>> {
    let mut file = b42_confined::open(home, rel).ok()?;
    let from = file.metadata().ok()?.len().saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut out = Vec::new();
    file.take(TAIL_BYTES).read_to_end(&mut out).ok()?;
    Some(out)
}

/// The totals are cumulative, and a line is repeated: the last one counts, none are summed.
fn last_count(text: &[u8]) -> Option<Usage> {
    text.rsplit(|b| *b == b'\n').find_map(|line| {
        let v: Value = serde_json::from_slice(line).ok()?;
        let payload = &v["payload"];
        if v["type"] != "event_msg" || payload["type"] != "token_count" {
            return None;
        }
        let total = payload["info"]["total_token_usage"].as_object()?;
        let num = |key: &str| {
            total
                .get(key)
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(MAX_TOKENS)
        };
        let cached = num("cached_input_tokens");
        Some(Usage {
            input: num("input_tokens").saturating_sub(cached),
            output: num("output_tokens"),
            cache_read: cached,
            ..Usage::default()
        })
    })
}
