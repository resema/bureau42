//! ID blocks reserved per feature. Two features shaped in parallel must not
//! both number their entries from "the next free number in the file", so each
//! feature reserves a block per kind once: `StR` and `SYS` before its first
//! Shape run, `ADR` before its first Design run. The blocks live in
//! `feature_ids` (migration 0012); the playbooks name the range and the checks
//! reject a number outside it.
//!
//! Gaps are allowed: a block is not used up, and IDs are never renumbered.

use crate::shape::FeatureLane;
use crate::store::Feature;
use anyhow::Result;
use b42_bug::ports::{CommitInfo, RepoRef};
use b42_pack::{Id, Kind, Layout};
use sqlx::PgPool;
use std::collections::BTreeSet;
use std::fmt;

/// ASSUMPTION: a feature reserves 10 StR numbers. The docs fix no size.
pub const STR_BLOCK: u32 = 10;
/// ASSUMPTION: a feature reserves 10 SYS numbers. The docs fix no size.
pub const SYS_BLOCK: u32 = 10;
/// ASSUMPTION: a feature reserves 5 ADR numbers (a feature rarely needs more
/// than a few real decisions). The docs fix no size.
pub const ADR_BLOCK: u32 = 5;

/// The size of a block of `kind`.
pub fn block_size(kind: Kind) -> u32 {
    match kind {
        Kind::Str => STR_BLOCK,
        Kind::Sys => SYS_BLOCK,
        Kind::Adr => ADR_BLOCK,
    }
}

/// The value of the `feature_ids.kind` column.
pub fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Str => "StR",
        Kind::Sys => "SYS",
        Kind::Adr => "ADR",
    }
}

/// A reserved block: the numbers `first ..= last()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    pub first: u32,
    pub count: u32,
}

impl Block {
    pub fn last(&self) -> u32 {
        self.first + self.count - 1
    }

    pub fn contains(&self, n: u32) -> bool {
        (self.first..=self.last()).contains(&n)
    }
}

impl fmt::Display for Block {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} to {}", self.first, self.last())
    }
}

/// The first number of a new block: one more than the highest number found in
/// the documents on the default branch and the highest reserved so far for the
/// repo and kind, across all features.
pub fn block_start(highest_in_docs: u32, highest_reserved: u32) -> u32 {
    1 + highest_in_docs.max(highest_reserved)
}

/// The numbers of the `### <kind>-n` headings of `text`.
pub fn headings(text: &str, kind: Kind) -> BTreeSet<u32> {
    text.lines()
        .filter_map(|l| heading_id(l).filter(|id| id.kind == kind))
        .map(|id| id.n)
        .collect()
}

/// The highest `### <kind>-n` heading number in `text` (0 when none).
pub fn highest_heading(text: &str, kind: Kind) -> u32 {
    headings(text, kind).last().copied().unwrap_or(0)
}

/// The ID of a heading line `### SYS-6 Title`, if it is one.
fn heading_id(line: &str) -> Option<Id> {
    let rest = line.strip_prefix("### ")?;
    let token = rest.split_whitespace().next()?;
    Id::parse(token.trim_end_matches(|c: char| !c.is_ascii_alphanumeric()))
}

/// The sections `### <kind>-n ...` of `text` whose number lies in `block`: each the heading
/// line and the lines up to the next heading, trimmed. A number met twice keeps its last
/// section.
pub fn sections_in(text: &str, kind: Kind, block: Block) -> Vec<String> {
    let mut out: Vec<(u32, String)> = Vec::new();
    let mut cur: Option<(u32, Vec<&str>)> = None;
    let flush = |cur: &mut Option<(u32, Vec<&str>)>, out: &mut Vec<(u32, String)>| {
        if let Some((n, lines)) = cur.take() {
            out.retain(|(m, _)| *m != n);
            out.push((n, lines.join("\n").trim().to_owned()));
        }
    };
    for line in text.lines() {
        if line.starts_with('#') {
            flush(&mut cur, &mut out);
            if let Some(id) = heading_id(line).filter(|id| id.kind == kind && block.contains(id.n))
            {
                cur = Some((id.n, vec![line]));
            }
        } else if let Some((_, lines)) = cur.as_mut() {
            lines.push(line);
        }
    }
    flush(&mut cur, &mut out);
    out.sort_by_key(|(n, _)| *n);
    out.into_iter().map(|(_, s)| s).collect()
}

/// The StR and SYS headings the commits add outside their blocks, as
/// `### SYS-31` style text.
pub fn headings_outside(commits: &[CommitInfo], str_block: Block, sys_block: Block) -> Vec<String> {
    let layout = Layout::default();
    let mut out: Vec<String> = Vec::new();
    for c in commits {
        for path in [&layout.str_file, &layout.sys_file] {
            for line in c.added.get(path).into_iter().flatten() {
                let Some(id) = heading_id(line) else { continue };
                let block = match id.kind {
                    Kind::Str => str_block,
                    Kind::Sys => sys_block,
                    Kind::Adr => continue,
                };
                if !block.contains(id.n) && !out.iter().any(|o| *o == id.to_string()) {
                    out.push(id.to_string());
                }
            }
        }
    }
    out
}

/// Check that no StR or SYS heading lies outside the feature's blocks.
pub fn check_ranges(
    commits: &[CommitInfo],
    str_block: Block,
    sys_block: Block,
) -> Result<(), String> {
    let outside = headings_outside(commits, str_block, sys_block);
    if outside.is_empty() {
        return Ok(());
    }
    Err(format!(
        "The commit adds headings outside the numbers reserved for this feature: {}. \
         Number StR entries only from {} (StR-{} to StR-{}) and SYS entries only from {} \
         (SYS-{} to SYS-{}), in order from the first number.",
        outside.join(", "),
        str_block.first,
        str_block.first,
        str_block.last(),
        sys_block.first,
        sys_block.first,
        sys_block.last(),
    ))
}

/// The block reserved for `feature_id` and `kind`, if any.
pub async fn get(pool: &PgPool, feature_id: i64, kind: Kind) -> Result<Option<Block>> {
    let row: Option<(i32, i32)> =
        sqlx::query_as("select first, count from feature_ids where feature_id = $1 and kind = $2")
            .bind(feature_id)
            .bind(kind_label(kind))
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(first, count)| Block {
        first: first as u32,
        count: count as u32,
    }))
}

/// Reserve the feature's block of `kind`, or return the one it already has.
/// `highest_in_docs` is the highest number found on the default branch. Safe
/// under concurrency: the transaction holds an advisory lock per repo, so two
/// features reserving at once get disjoint blocks.
pub async fn reserve(
    pool: &PgPool,
    f: &Feature,
    kind: Kind,
    highest_in_docs: u32,
) -> Result<Block> {
    let mut tx = pool.begin().await?;
    // Key space 0x4234 ("B4") for this lock, the repo id within it.
    sqlx::query("select pg_advisory_xact_lock(16948, $1::int)")
        .bind(f.repo_id)
        .execute(&mut *tx)
        .await?;
    let label = kind_label(kind);
    let have: Option<(i32, i32)> =
        sqlx::query_as("select first, count from feature_ids where feature_id = $1 and kind = $2")
            .bind(f.id)
            .bind(label)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((first, count)) = have {
        return Ok(Block {
            first: first as u32,
            count: count as u32,
        });
    }
    let (reserved,): (i32,) = sqlx::query_as(
        "select coalesce(max(i.first + i.count - 1), 0) from feature_ids i \
         join features x on x.id = i.feature_id where x.repo_id = $1 and i.kind = $2",
    )
    .bind(f.repo_id)
    .bind(label)
    .fetch_one(&mut *tx)
    .await?;
    let block = Block {
        first: block_start(highest_in_docs, reserved as u32),
        count: block_size(kind),
    };
    sqlx::query("insert into feature_ids (feature_id, kind, first, count) values ($1, $2, $3, $4)")
        .bind(f.id)
        .bind(label)
        .bind(block.first as i32)
        .bind(block.count as i32)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(block)
}

impl FeatureLane {
    /// The feature's StR and SYS blocks, reserved on the first call. The
    /// highest numbers come from the requirement files on the default branch.
    pub(crate) async fn shape_blocks(&self, f: &Feature, repo: &RepoRef) -> Result<(Block, Block)> {
        let layout = Layout::default();
        let mut out = [Block { first: 0, count: 0 }; 2];
        for (slot, kind, path) in [
            (0, Kind::Str, &layout.str_file),
            (1, Kind::Sys, &layout.sys_file),
        ] {
            out[slot] = match get(&self.pool, f.id, kind).await? {
                Some(b) => b,
                None => {
                    let text = self
                        .ports
                        .code
                        .read_file(repo, &repo.default_branch, path)
                        .await?
                        .unwrap_or_default();
                    reserve(&self.pool, f, kind, highest_heading(&text, kind)).await?
                }
            };
        }
        Ok((out[0], out[1]))
    }

    /// The feature's ADR block, reserved on the first call. The highest number
    /// comes from the ADR folder on the default branch.
    pub(crate) async fn adr_block(&self, f: &Feature, repo: &RepoRef) -> Result<Block> {
        if let Some(b) = get(&self.pool, f.id, Kind::Adr).await? {
            return Ok(b);
        }
        let names = self
            .ports
            .code
            .list_dir(repo, &repo.default_branch, &Layout::default().adr_dir)
            .await?;
        reserve(&self.pool, f, Kind::Adr, highest_adr(&names)).await
    }
}

/// The highest ADR number among the file names in the ADR folder (0 when none).
pub fn highest_adr(names: &[String]) -> u32 {
    names
        .iter()
        .filter_map(|n| crate::design::adr_number(n))
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use b42_bug::fakes::commit;

    const SYS: &str = "docs/requirements/system.md";
    const STR: &str = "docs/requirements/stakeholder.md";

    fn blk(first: u32, count: u32) -> Block {
        Block { first, count }
    }

    #[test]
    fn sections_in_returns_the_entries_of_the_block_with_their_text() {
        let text = "# System\n\n### SYS-5 Old\n\nold text\n\n### SYS-6 New\n\nTHE SYSTEM SHALL a.\n\n- more\n\n## Next\n\n### SYS-7 Newer\nb\n";
        assert_eq!(
            sections_in(text, Kind::Sys, blk(6, 2)),
            [
                "### SYS-6 New\n\nTHE SYSTEM SHALL a.\n\n- more",
                "### SYS-7 Newer\nb"
            ]
        );
        assert!(sections_in(text, Kind::Str, blk(6, 2)).is_empty());
    }

    #[test]
    fn ids_a_block_starts_after_the_docs_and_after_every_reservation() {
        assert_eq!(block_start(0, 0), 1);
        assert_eq!(block_start(5, 0), 6);
        assert_eq!(block_start(5, 15), 16);
        assert_eq!(block_start(20, 15), 21);
        assert_eq!(blk(6, 10).last(), 15);
        assert!(blk(6, 10).contains(6) && blk(6, 10).contains(15));
        assert!(!blk(6, 10).contains(5) && !blk(6, 10).contains(16));
        assert_eq!(blk(6, 10).to_string(), "6 to 15");
    }

    #[test]
    fn ids_the_highest_heading_is_read_per_kind() {
        let t =
            "# System\n\n### SYS-5 A\ntext SYS-99\n### SYS-12: B\n### StR-30 C\n#### SYS-77 D\n";
        assert_eq!(highest_heading(t, Kind::Sys), 12);
        assert_eq!(highest_heading(t, Kind::Str), 30);
        assert_eq!(highest_heading("", Kind::Sys), 0);
        let adrs: Vec<String> = ["ADR-0007-a.md", "README.md", "ADR-0010-b.md"]
            .map(String::from)
            .to_vec();
        assert_eq!(highest_adr(&adrs), 10);
        assert_eq!(highest_adr(&[]), 0);
    }

    #[test]
    fn ids_headings_inside_the_blocks_pass() {
        let c = vec![commit(
            "Shape #1: t",
            &[
                (STR, &["### StR-1 A", "text"]),
                (SYS, &["### SYS-6 B", "### SYS-15 C"]),
            ],
        )];
        assert_eq!(check_ranges(&c, blk(1, 10), blk(6, 10)), Ok(()));
    }

    #[test]
    fn ids_headings_outside_a_block_name_the_heading_and_the_range() {
        let c = vec![commit(
            "Shape #1: t",
            &[
                (STR, &["### StR-11 A"]),
                (SYS, &["### SYS-5 B", "### SYS-16 C", "### SYS-6 ok"]),
            ],
        )];
        let e = check_ranges(&c, blk(1, 10), blk(6, 10)).unwrap_err();
        for want in [
            "StR-11",
            "SYS-5",
            "SYS-16",
            "SYS-6 to SYS-15",
            "StR-1 to StR-10",
        ] {
            assert!(e.contains(want), "{want}: {e}");
        }
        assert!(!e.contains("ok"), "{e}");
    }
}
