//! The seeded bugs of the demo project, embedded in the binary.

use anyhow::{Context, Result};

/// One seeded bug: the patch that introduces it and the issue a user would file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seed {
    pub n: u32,
    pub title: String,
    pub body: String,
    pub patch: &'static str,
}

const PATCHES: [&str; 3] = [
    include_str!("../../../demo/seeds/seed-1.patch"),
    include_str!("../../../demo/seeds/seed-2.patch"),
    include_str!("../../../demo/seeds/seed-3.patch"),
];

const SEEDS_MD: &str = include_str!("../../../demo/seeds/seeds.md");

/// Seed `n` (1-based), or `None` if there is no such seed.
pub fn seed(n: u32) -> Result<Option<Seed>> {
    let Some(patch) = n.checked_sub(1).and_then(|i| PATCHES.get(i as usize)) else {
        return Ok(None);
    };
    let (title, body) = parse(SEEDS_MD, n)?;
    Ok(Some(Seed {
        n,
        title,
        body,
        patch,
    }))
}

/// Title and issue text of seed `n` from `seeds.md`: the heading
/// `## Seed N: <title>` (first letter upper-cased) and the `**Issue text:**` line.
fn parse(md: &str, n: u32) -> Result<(String, String)> {
    let head = format!("## Seed {n}: ");
    let mut lines = md.lines().skip_while(|l| !l.starts_with(&head));
    let title = lines
        .next()
        .and_then(|l| l.strip_prefix(head.as_str()))
        .with_context(|| format!("seed {n} not found in seeds.md"))?;
    let body = lines
        .take_while(|l| !l.starts_with("## "))
        .find_map(|l| l.strip_prefix("**Issue text:** "))
        .with_context(|| format!("seed {n} has no issue text in seeds.md"))?;
    let mut chars = title.chars();
    let title = match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    };
    Ok((title, body.trim().to_string()))
}

/// One prepared feature idea: the issue a product person would file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureIdea {
    pub n: u32,
    pub title: String,
    pub body: String,
}

const FEATURES: [&str; 5] = [
    include_str!("../../../demo/seeds/features/feature-1.md"),
    include_str!("../../../demo/seeds/features/feature-2.md"),
    include_str!("../../../demo/seeds/features/feature-3.md"),
    include_str!("../../../demo/seeds/features/feature-4.md"),
    include_str!("../../../demo/seeds/features/feature-5.md"),
];

/// Feature idea `n` (1-based). The first line of its file is the title, the
/// rest the body. An unknown `n` is a refusal.
pub fn feature_idea(n: u32) -> Result<FeatureIdea> {
    let Some(text) = n.checked_sub(1).and_then(|i| FEATURES.get(i as usize)) else {
        return crate::refuse(format!("there is no feature idea {n}; ideas are 1 to 5"));
    };
    let (title, body) = text.trim().split_once('\n').unwrap_or((text.trim(), ""));
    Ok(FeatureIdea {
        n,
        title: title.trim().to_string(),
        body: body.trim().to_string(),
    })
}
