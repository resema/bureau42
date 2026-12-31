//! Context pack builder for the Shape, Design and Cut steps (SYS-25).
//!
//! Pure and deterministic: no database, no network, no agent. Documents are
//! read through the [`Docs`] trait, so tests use an in-memory map and the
//! daemon uses the target repo's checkout.
//!
//! ID normalisation: an ID is a kind and a number. Kind is matched
//! case-insensitively (`SYS`, `StR`, `ADR`) and written back as `SYS-n`,
//! `StR-n`, `ADR-nnnn`. Leading zeros are not significant, so `ADR-4` and
//! `ADR-0004` are the same ID, shown as `ADR-0004` (the file naming of
//! `docs/arc42/09-decisions`); SYS and StR are shown without padding.
//! `v1 SYS-9` (a v1 requirement, see `docs/requirements/system.md`) is not a
//! citation.

use std::collections::BTreeMap;
use std::fmt;

/// Kind of a citable document item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Str,
    Sys,
    Adr,
}

/// A normalised ID. Orders by kind (StR, SYS, ADR), then number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id {
    pub kind: Kind,
    pub n: u32,
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            Kind::Str => write!(f, "StR-{}", self.n),
            Kind::Sys => write!(f, "SYS-{}", self.n),
            Kind::Adr => write!(f, "ADR-{:04}", self.n),
        }
    }
}

impl Id {
    /// Parse `SYS-25`, `StR-3`, `ADR-4`, `ADR-0004` (whole string).
    pub fn parse(s: &str) -> Option<Id> {
        let (id, rest) = parse_prefix(s)?;
        rest.is_empty().then_some(id)
    }
}

fn parse_prefix(s: &str) -> Option<(Id, &str)> {
    let (kind, rest) = if let Some(r) = strip_ci(s, "SYS-") {
        (Kind::Sys, r)
    } else if let Some(r) = strip_ci(s, "STR-") {
        (Kind::Str, r)
    } else {
        (Kind::Adr, strip_ci(s, "ADR-")?)
    };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let n = rest[..digits].parse().ok()?;
    Some((Id { kind, n }, &rest[digits..]))
}

fn strip_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &s[prefix.len()..])
}

/// The IDs a text cites, normalised, without duplicates, in order of first
/// appearance. An ID counts only at a word start (not inside `XSYS-1`) and
/// not when a digit run continues into a letter (`SYS-1a`).
pub fn cited_ids(text: &str) -> Vec<Id> {
    let mut out: Vec<Id> = Vec::new();
    let bytes = text.as_bytes();
    for (i, _) in text.char_indices() {
        if i > 0 {
            let prev = bytes[i - 1];
            if prev.is_ascii_alphanumeric() || prev == b'_' {
                continue;
            }
            if text[..i].ends_with("v1 ") || text[..i].ends_with("V1 ") {
                continue;
            }
        }
        if let Some((id, rest)) = parse_prefix(&text[i..]) {
            if rest
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            {
                continue;
            }
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

fn heading_level(line: &str) -> Option<(usize, &str)> {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &line[hashes..];
    rest.starts_with(' ').then(|| (hashes, rest.trim()))
}

/// The section of heading `### SYS-n Title` (or `### StR-n ...`) in
/// `markdown`: from its heading line up to, not including, the next heading
/// of the same or a higher level. Headings inside code fences are ignored.
/// For ADR IDs use [`find_adr`]; this returns `None` for them.
pub fn extract_section(markdown: &str, id: Id) -> Option<String> {
    if id.kind == Kind::Adr {
        return None;
    }
    let mut start: Option<(usize, usize)> = None; // (byte offset, level)
    let mut end = markdown.len();
    let mut offset = 0;
    let mut fenced = false;
    for line in markdown.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        if trimmed.trim_start().starts_with("```") || trimmed.trim_start().starts_with("~~~") {
            fenced = !fenced;
        } else if !fenced && let Some((level, text)) = heading_level(trimmed) {
            match start {
                None => {
                    // The heading must start with the ID, then end or a space.
                    if let Some((found, rest)) = parse_prefix(text)
                        && found == id
                        && (rest.is_empty() || rest.starts_with(|c: char| !c.is_alphanumeric()))
                    {
                        start = Some((offset, level));
                    }
                }
                Some((_, l)) if level <= l => {
                    end = offset;
                    break;
                }
                Some(_) => {}
            }
        }
        offset += line.len();
    }
    let (s, _) = start?;
    Some(markdown[s..end].trim_end().to_string() + "\n")
}

/// Where the documents live, relative to the repo root. ASSUMPTION: the StR
/// file name (`docs/requirements/stakeholder.md`) is not decided yet.
#[derive(Debug, Clone)]
pub struct Layout {
    pub sys_file: String,
    pub str_file: String,
    pub adr_dir: String,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            sys_file: "docs/requirements/system.md".into(),
            str_file: "docs/requirements/stakeholder.md".into(),
            adr_dir: "docs/arc42/09-decisions".into(),
        }
    }
}

/// Read access to the repo's documents. Paths are relative to the repo root,
/// with `/` separators.
pub trait Docs {
    fn read(&self, path: &str) -> Option<String>;
    /// File names (not paths) directly inside `dir`.
    fn list(&self, dir: &str) -> Vec<String>;
}

/// In-memory documents: path -> content.
impl Docs for BTreeMap<String, String> {
    fn read(&self, path: &str) -> Option<String> {
        self.get(path).cloned()
    }
    fn list(&self, dir: &str) -> Vec<String> {
        let prefix = format!("{}/", dir.trim_end_matches('/'));
        self.keys()
            .filter_map(|k| k.strip_prefix(&prefix))
            .filter(|rest| !rest.contains('/'))
            .map(str::to_string)
            .collect()
    }
}

/// Find the file of ADR `n` in `dir` (`ADR-0004-<slug>.md`) and read it. With
/// several matches the first in name order wins.
pub fn find_adr(docs: &dyn Docs, dir: &str, n: u32) -> Option<String> {
    let mut names = docs.list(dir);
    names.sort();
    let name = names.into_iter().find(|name| {
        name.ends_with(".md")
            && matches!(parse_prefix(name), Some((id, rest))
                if id.kind == Kind::Adr && id.n == n && (rest.starts_with('-') || rest == ".md"))
    })?;
    docs.read(&format!("{}/{}", dir.trim_end_matches('/'), name))
}

/// Everything a pack is built from.
pub struct Inputs<'a> {
    pub issue: &'a str,
    pub docs: &'a dyn Docs,
    pub layout: Layout,
    pub previous: Option<&'a str>,
    pub note: Option<&'a str>,
    /// Limit on the total characters of all parts.
    pub limit: usize,
}

/// What a note of bureau42 says about its author (F179). A note that holds it is not packed
/// as the owner's.
pub const BUREAU42_MARKER: &str = "bureau42 in auto mode, unconfirmed";

/// Default limit per step (SYS-25, ASSUMPTION: 40 000 characters).
pub const DEFAULT_LIMIT: usize = 40_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    Issue,
    Cited(Id),
    Previous,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub kind: PartKind,
    pub content: String,
}

impl Part {
    pub fn chars(&self) -> usize {
        self.content.chars().count()
    }

    /// File name in /context: fixed by position and ID, never by what else is
    /// in the pack.
    pub fn file_name(&self) -> String {
        match self.kind {
            PartKind::Issue => "00-issue.md".into(),
            PartKind::Cited(id) => format!("10-{id}.md"),
            PartKind::Previous => "20-previous-result.md".into(),
            PartKind::Note if self.content.contains(BUREAU42_MARKER) => "30-auto-note.md".into(),
            PartKind::Note => "30-owner-note.md".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    /// Issue, cited sections (StR, SYS, ADR, by number), previous result,
    /// note, in that order.
    pub parts: Vec<Part>,
    /// Cited IDs dropped for size, in the order they were dropped.
    pub dropped: Vec<Id>,
    /// Cited IDs not found in the documents.
    pub missing: Vec<Id>,
    pub limit: usize,
    /// True when the parts that are never dropped exceed the limit by
    /// themselves.
    pub over_limit: bool,
}

/// Build the pack.
///
/// Cited IDs are taken from the issue, then the previous result, then the
/// note. A citation later in that sequence is more recent; an ID cited again
/// takes its latest position. When the total is over `limit`, cited sections
/// are dropped, least recently cited first, until it fits. The issue, the
/// previous result and the owner's note are never truncated or dropped; if
/// they alone exceed the limit, `over_limit` is set and every cited section
/// is dropped.
pub fn build_pack(inputs: &Inputs) -> Pack {
    let mut sequence: Vec<Id> = Vec::new(); // oldest first
    for text in [Some(inputs.issue), inputs.previous, inputs.note]
        .into_iter()
        .flatten()
    {
        for id in cited_ids(text) {
            sequence.retain(|x| *x != id);
            sequence.push(id);
        }
    }

    let mut found: BTreeMap<Id, String> = BTreeMap::new();
    let mut missing = Vec::new();
    for id in sequence.iter().copied() {
        match load(inputs, id) {
            Some(text) => {
                found.insert(id, text);
            }
            None => missing.push(id),
        }
    }
    missing.sort();

    let fixed = |p: &Part| p.chars();
    let issue = Part {
        kind: PartKind::Issue,
        content: inputs.issue.to_string(),
    };
    let previous = inputs.previous.map(|t| Part {
        kind: PartKind::Previous,
        content: t.to_string(),
    });
    let note = inputs.note.map(|t| Part {
        kind: PartKind::Note,
        content: t.to_string(),
    });
    let fixed_total: usize = [Some(&issue), previous.as_ref(), note.as_ref()]
        .into_iter()
        .flatten()
        .map(fixed)
        .sum();

    let mut total = fixed_total + found.values().map(|s| s.chars().count()).sum::<usize>();
    let mut dropped = Vec::new();
    for id in sequence.iter().copied() {
        if total <= inputs.limit {
            break;
        }
        if let Some(text) = found.remove(&id) {
            total -= text.chars().count();
            dropped.push(id);
        }
    }

    let mut parts = vec![issue];
    parts.extend(found.into_iter().map(|(id, content)| Part {
        kind: PartKind::Cited(id),
        content,
    }));
    parts.extend(previous);
    parts.extend(note);

    Pack {
        parts,
        dropped,
        missing,
        limit: inputs.limit,
        over_limit: fixed_total > inputs.limit,
    }
}

fn load(inputs: &Inputs, id: Id) -> Option<String> {
    let l = &inputs.layout;
    match id.kind {
        Kind::Sys => extract_section(&inputs.docs.read(&l.sys_file)?, id),
        Kind::Str => extract_section(&inputs.docs.read(&l.str_file)?, id),
        Kind::Adr => find_adr(inputs.docs, &l.adr_dir, id.n),
    }
}

impl Pack {
    /// Files for the container's /context: (name, content), one per part, in
    /// pack order. The same inputs give the same names and bytes.
    pub fn files(&self) -> Vec<(String, String)> {
        self.parts
            .iter()
            .map(|p| (p.file_name(), p.content.clone()))
            .collect()
    }

    /// Total characters of all parts.
    pub fn chars(&self) -> usize {
        self.parts.iter().map(Part::chars).sum()
    }

    /// Plain-text listing of what is in the pack, for the log and for the
    /// step's prompt.
    pub fn listing(&self) -> String {
        let mut s = format!(
            "context pack: {} of {} characters\n",
            self.chars(),
            self.limit
        );
        for p in &self.parts {
            s.push_str(&format!("  in: {} ({} chars)\n", p.file_name(), p.chars()));
        }
        for id in &self.dropped {
            s.push_str(&format!("  dropped (size): {id}\n"));
        }
        for id in &self.missing {
            s.push_str(&format!("  missing (not found): {id}\n"));
        }
        if self.over_limit {
            s.push_str("  warning: issue, previous result and note alone exceed the limit\n");
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYSTEM: &str = "# System requirements\n\n## G1: a\n\n### SYS-1 First\n\nOne.\n\n```\n### SYS-99 in a fence\n```\n\n### SYS-2 Middle\n\nTwo.\n\n#### Detail\n\nDeeper.\n\n### SYS-3 Last\n\nThree.\n\n## G2: b\n\n### SYS-25 Context pack\n\nTwentyfive.\n";

    fn id(s: &str) -> Id {
        Id::parse(s).unwrap()
    }

    fn docs() -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        m.insert("docs/requirements/system.md".into(), SYSTEM.into());
        m.insert(
            "docs/requirements/stakeholder.md".into(),
            "### StR-1 Need\n\nA need.\n\n### StR-2 Other\n\nOther.\n".into(),
        );
        m.insert(
            "docs/arc42/09-decisions/ADR-0004-blocks.md".into(),
            "# ADR-0004: Blocks\n\nBody.\n".into(),
        );
        m.insert(
            "docs/arc42/09-decisions/ADR-0005-shape.md".into(),
            "# ADR-0005: Shape\n".into(),
        );
        m
    }

    fn inputs<'a>(d: &'a BTreeMap<String, String>, issue: &'a str, limit: usize) -> Inputs<'a> {
        Inputs {
            issue,
            docs: d,
            layout: Layout::default(),
            previous: None,
            note: None,
            limit,
        }
    }

    #[test]
    fn sys25_extract_first_middle_last() {
        let first = extract_section(SYSTEM, id("SYS-1")).unwrap();
        assert_eq!(
            first,
            "### SYS-1 First\n\nOne.\n\n```\n### SYS-99 in a fence\n```\n"
        );
        let mid = extract_section(SYSTEM, id("SYS-2")).unwrap();
        assert_eq!(mid, "### SYS-2 Middle\n\nTwo.\n\n#### Detail\n\nDeeper.\n");
        // SYS-3 ends at the higher-level "## G2" heading.
        assert_eq!(
            extract_section(SYSTEM, id("SYS-3")).unwrap(),
            "### SYS-3 Last\n\nThree.\n"
        );
        // The very last section runs to the end of the file.
        assert_eq!(
            extract_section(SYSTEM, id("SYS-25")).unwrap(),
            "### SYS-25 Context pack\n\nTwentyfive.\n"
        );
        assert!(extract_section(SYSTEM, id("SYS-99")).is_none());
        assert!(
            extract_section(SYSTEM, id("SYS-2"))
                .unwrap()
                .find("SYS-25")
                .is_none()
        );
    }

    #[test]
    fn sys25_missing_id_is_reported_not_a_panic() {
        let d = docs();
        let pack = build_pack(&inputs(&d, "see SYS-77, ADR-9 and StR-1", 10_000));
        assert_eq!(pack.missing, vec![id("SYS-77"), id("ADR-9")]);
        assert!(pack.listing().contains("missing (not found): SYS-77"));
        assert!(pack.listing().contains("missing (not found): ADR-0009"));
        assert!(pack.files().iter().any(|(n, _)| n == "10-StR-1.md"));
        // A missing document file is the same as a missing ID.
        let empty = BTreeMap::new();
        let pack = build_pack(&inputs(&empty, "SYS-1", 100));
        assert_eq!(pack.missing, vec![id("SYS-1")]);
    }

    #[test]
    fn sys25_citations_dedup_and_adr_normalisation() {
        let text = "SYS-25, then ADR-4 and adr-0004, StR-3; SYS-25 again; v1 SYS-9; XSYS-5; SYS-7a; ADR-0004.";
        assert_eq!(
            cited_ids(text),
            vec![id("SYS-25"), id("ADR-4"), id("StR-3")]
        );
        assert_eq!(id("ADR-4"), id("ADR-0004"));
        assert_eq!(id("ADR-4").to_string(), "ADR-0004");
        assert_eq!(id("SYS-007").to_string(), "SYS-7");
        assert_eq!(Id::parse("SYS-"), None);
        assert_eq!(cited_ids("(SYS-1)\nSYS-2."), vec![id("SYS-1"), id("SYS-2")]);
    }

    #[test]
    fn sys25_adr_found_by_number() {
        let d = docs();
        let pack = build_pack(&inputs(&d, "ADR-4", 10_000));
        let files = pack.files();
        assert_eq!(files[1].0, "10-ADR-0004.md");
        assert_eq!(files[1].1, "# ADR-0004: Blocks\n\nBody.\n");
    }

    #[test]
    fn sys25_limit_drops_sections_never_issue_or_note() {
        let d = docs();
        let issue = "Issue cites SYS-1, SYS-2 and ADR-4.";
        let note = "Note cites StR-1 and says more.";
        let mk = |limit| {
            let mut i = inputs(&d, issue, limit);
            i.previous = Some("previous result");
            i.note = Some(note);
            build_pack(&i)
        };
        let full = mk(10_000);
        assert!(full.dropped.is_empty());
        assert_eq!(full.parts.len(), 7);
        let fixed = issue.len() + "previous result".len() + note.len();

        // Room for the fixed parts only: all cited sections go, oldest citation first.
        let tight = mk(fixed);
        assert_eq!(
            tight.dropped,
            vec![id("SYS-1"), id("SYS-2"), id("ADR-4"), id("StR-1")]
        );
        assert_eq!(tight.parts.len(), 3);
        assert!(!tight.over_limit);

        // Below the fixed size: still never truncated.
        let tiny = mk(5);
        assert!(tiny.over_limit);
        let files = tiny.files();
        assert_eq!(files[0].1, issue);
        assert_eq!(files[2].1, note);
        assert!(tiny.listing().contains("dropped (size): SYS-1"));

        // Partial: only as many dropped as needed.
        let sys1 = extract_section(SYSTEM, id("SYS-1")).unwrap().len();
        let some = mk(full.chars() - sys1);
        assert_eq!(some.dropped, vec![id("SYS-1")]);
        assert!(some.chars() <= full.chars() - sys1);
    }

    #[test]
    fn sys25_output_is_deterministic() {
        let d = docs();
        let run = || {
            let mut i = inputs(&d, "ADR-5 SYS-2 StR-2 SYS-1", 150);
            i.note = Some("SYS-1 again");
            build_pack(&i)
        };
        let (a, b) = (run(), run());
        assert_eq!(a, b);
        assert_eq!(a.files(), b.files());
        assert_eq!(a.listing(), b.listing());
        // File order is fixed: issue, cited by kind and number, previous, note.
        let names: Vec<String> = build_pack(&inputs(&d, "ADR-5 SYS-2 StR-2 SYS-1", 10_000))
            .files()
            .into_iter()
            .map(|f| f.0)
            .collect();
        assert_eq!(
            names,
            [
                "00-issue.md",
                "10-StR-2.md",
                "10-SYS-1.md",
                "10-SYS-2.md",
                "10-ADR-0005.md"
            ]
        );
    }
}
