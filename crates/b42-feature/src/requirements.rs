//! F149 (arc42 06 "The requirements pass", 08 "When a requirement is
//! fulfilled"): the copy of the requirements in Postgres and their status.

use crate::State;
use crate::sched::{SATISFIED, SHIPPED};
use crate::shape::{branch, feature_md};
use anyhow::{Context, Result};
use b42_bug::ports::{CodeHost, RepoRef};
use b42_pack::{Id, Kind, Layout, cited_ids};
use sqlx::{PgPool, Postgres, Transaction};
use std::collections::{BTreeMap, BTreeSet};

/// Whether a requirement is fulfilled. It is shown as `fulfilled`,
/// `k of n stories shipped`, `proposed` or `no story yet`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Fulfilled,
    NotYet { shipped: usize, stories: usize },
    Proposed,
    NoStoryYet,
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Status::Fulfilled => f.write_str("fulfilled"),
            Status::NotYet { shipped, stories } => {
                write!(f, "{shipped} of {stories} stories shipped")
            }
            Status::Proposed => f.write_str("proposed"),
            Status::NoStoryYet => f.write_str("no story yet"),
        }
    }
}

/// A story that builds a requirement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementStory {
    /// The issue number of its feature.
    pub feature: i32,
    /// Its number in the feature.
    pub n: i32,
    /// Its id in the plan, such as `csv-writer`.
    pub slug: String,
    pub state: String,
}

/// One requirement as the owner reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    pub id: String,
    pub title: String,
    pub text: String,
    /// The ids of the linked requirements, in number order.
    pub links: Vec<String>,
    /// By feature and number.
    pub stories: Vec<RequirementStory>,
    /// The issue number of the feature it is from.
    pub feature: Option<i32>,
    pub file: String,
    pub status: Status,
}

/// One entry of a requirements file.
struct Entry {
    id: Id,
    title: String,
    text: String,
    file: String,
    /// For a SYS, the StR its entry names, comma separated.
    str_id: Option<String>,
}

/// A feature with a design pull request.
#[derive(sqlx::FromRow)]
struct Designed {
    id: i64,
    issue_number: i32,
    pr_number: i32,
}

/// One pass over one repository.
pub async fn pass(pool: &PgPool, code: &dyn CodeHost, repo: &RepoRef) -> Result<()> {
    forget_dropped(pool, repo.id).await?;
    let mut main = default_branch_pass(pool, code, repo).await;
    let main_read = main.is_ok();
    let features: Vec<Designed> = sqlx::query_as(
        "select id, issue_number, pr_number from features \
         where repo_id = $1 and pr_number is not null and state <> 'dropped' order by id",
    )
    .bind(repo.id)
    .fetch_all(pool)
    .await?;
    // One failure does not stop the others; the first one is returned.
    for f in features {
        let one = feature_pass(pool, code, repo, &f, main_read)
            .await
            .with_context(|| format!("requirements of feature #{}", f.issue_number));
        main = main.and(one);
    }
    main
}

/// The branch rows and links of dropped features go.
async fn forget_dropped(pool: &PgPool, repo_id: i64) -> Result<()> {
    let mut tx = pool.begin().await?;
    for table in ["requirements", "feature_requirements", "requirement_heads"] {
        sqlx::query(&format!(
            "delete from {table} where feature_id in \
             (select id from features where repo_id = $1 and state = 'dropped')"
        ))
        .bind(repo_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn stored_head(pool: &PgPool, repo_id: i64, feature: Option<i64>) -> Result<Option<String>> {
    Ok(sqlx::query_scalar(
        "select head from requirement_heads \
         where repo_id = $1 and feature_id is not distinct from $2",
    )
    .bind(repo_id)
    .bind(feature)
    .fetch_optional(pool)
    .await?)
}

async fn default_branch_pass(pool: &PgPool, code: &dyn CodeHost, repo: &RepoRef) -> Result<()> {
    let head = code.main_head(repo).await?;
    if stored_head(pool, repo.id, None).await?.as_ref() == Some(&head) {
        return Ok(());
    }
    let layout = Layout::default();
    let mut entries = entries(
        &read_or_empty(code, repo, &head, &layout.str_file).await?,
        Kind::Str,
        &layout.str_file,
    );
    entries.extend(self::entries(
        &read_or_empty(code, repo, &head, &layout.sys_file).await?,
        Kind::Sys,
        &layout.sys_file,
    ));
    let mut tx = pool.begin().await?;
    replace_rows(&mut tx, repo.id, None, &entries).await?;
    store_head(&mut tx, repo.id, None, &head).await?;
    tx.commit().await?;
    Ok(())
}

async fn feature_pass(
    pool: &PgPool,
    code: &dyn CodeHost,
    repo: &RepoRef,
    f: &Designed,
    main_read: bool,
) -> Result<()> {
    // Stored instead of a commit once the merged feature.md was read.
    let merged = format!("merged #{}", f.pr_number);
    let stored = stored_head(pool, repo.id, Some(f.id)).await?;
    if stored.as_ref() == Some(&merged) {
        return Ok(());
    }
    let layout = Layout::default();
    if code.pr_merge_sha(repo, f.pr_number).await?.is_some() {
        // The branch rows stay until the default branch's rows could be read.
        if !main_read {
            return Ok(());
        }
        let at = &repo.default_branch;
        let md = read_or_empty(code, repo, at, &feature_md(f.issue_number)).await?;
        let sys = read_or_empty(code, repo, at, &layout.sys_file).await?;
        let sys = entries(&sys, Kind::Sys, &layout.sys_file);
        let fulfilled = fulfilled(pool, f.id, &md, &sys).await?;
        let mut tx = pool.begin().await?;
        replace_rows(&mut tx, repo.id, Some(f.id), &[]).await?;
        replace_links(&mut tx, f.id, &fulfilled).await?;
        store_head(&mut tx, repo.id, Some(f.id), &merged).await?;
        tx.commit().await?;
        return Ok(());
    }
    let head = code
        .pr_head_sha(repo, f.pr_number)
        .await
        .with_context(|| format!("the head of {}", branch(f.issue_number)))?;
    if stored.as_ref() == Some(&head) {
        return Ok(());
    }
    let str_text = read_or_empty(code, repo, &head, &layout.str_file).await?;
    let sys_text = read_or_empty(code, repo, &head, &layout.sys_file).await?;
    let md = read_or_empty(code, repo, &head, &feature_md(f.issue_number)).await?;
    let mut all = entries(&str_text, Kind::Str, &layout.str_file);
    all.extend(entries(&sys_text, Kind::Sys, &layout.sys_file));
    let fulfilled = fulfilled(pool, f.id, &md, &all).await?;
    let mut tx = pool.begin().await?;
    replace_rows(&mut tx, repo.id, Some(f.id), &all).await?;
    replace_links(&mut tx, f.id, &fulfilled).await?;
    store_head(&mut tx, repo.id, Some(f.id), &head).await?;
    tx.commit().await?;
    Ok(())
}

/// The text of a file; empty when the ref does not have it.
async fn read_or_empty(
    code: &dyn CodeHost,
    repo: &RepoRef,
    git_ref: &str,
    path: &str,
) -> Result<String> {
    Ok(code
        .read_file(repo, git_ref, path)
        .await?
        .unwrap_or_default())
}

/// The `### <kind>-n Title` entries of `markdown`, each with the lines up to
/// the next heading. A number met twice keeps its last entry.
fn entries(markdown: &str, kind: Kind, file: &str) -> Vec<Entry> {
    let mut found: BTreeMap<u32, (Id, String, Vec<&str>)> = BTreeMap::new();
    let mut current: Option<u32> = None;
    let mut fenced = false;
    for line in markdown.lines() {
        let start = line.trim_start();
        if start.starts_with("```") || start.starts_with("~~~") {
            fenced = !fenced;
        } else if !fenced && line.starts_with('#') && line.trim_start_matches('#').starts_with(' ')
        {
            current = None;
            let Some(rest) = line.strip_prefix("### ") else {
                continue;
            };
            let (token, title) = rest.trim().split_once(' ').unwrap_or((rest.trim(), ""));
            let token = token.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
            if let Some(id) = Id::parse(token).filter(|id| id.kind == kind) {
                found.insert(id.n, (id, title.trim().to_owned(), Vec::new()));
                current = Some(id.n);
            }
            continue;
        }
        if let Some((_, _, lines)) = current.and_then(|n| found.get_mut(&n)) {
            lines.push(line);
        }
    }
    found
        .into_values()
        .map(|(id, title, lines)| {
            let text = lines.join("\n").trim().to_owned();
            Entry {
                id,
                title,
                str_id: (kind == Kind::Sys).then(|| named_str(&text)).flatten(),
                text,
                file: file.to_owned(),
            }
        })
        .collect()
}

/// The StR named by the note `(StR-n.` or `(StR-n, StR-m.` of a SYS entry.
fn named_str(text: &str) -> Option<String> {
    let note = &text[text.rfind("(StR-")? + 1..];
    let end = note.find(['.', ';', ':', ')']).unwrap_or(note.len());
    let ids: Vec<String> = cited_ids(&note[..end])
        .into_iter()
        .filter(|id| id.kind == Kind::Str)
        .map(|id| id.to_string())
        .collect();
    (!ids.is_empty()).then(|| ids.join(","))
}

/// The ids of `kind` on the `<label>` lines of feature.md.
fn listed<'a>(md: &'a str, label: &'a str, kind: Kind) -> impl Iterator<Item = Id> + 'a {
    md.lines()
        .filter_map(move |l| l.trim().strip_prefix(label))
        .flat_map(cited_ids)
        .filter(move |id| id.kind == kind)
}

/// What a feature fulfils: the StR of `Serves:`, the SYS of `Reuses:` and the
/// SYS of its reserved block that `entries` has.
async fn fulfilled(
    pool: &PgPool,
    feature: i64,
    md: &str,
    entries: &[Entry],
) -> Result<BTreeSet<Id>> {
    let block = crate::ids::get(pool, feature, Kind::Sys).await?;
    let mut out: BTreeSet<Id> = listed(md, "Serves:", Kind::Str).collect();
    out.extend(listed(md, "Reuses:", Kind::Sys));
    out.extend(
        entries
            .iter()
            .map(|e| e.id)
            .filter(|id| id.kind == Kind::Sys && block.is_some_and(|b| b.contains(id.n))),
    );
    Ok(out)
}

async fn replace_rows(
    tx: &mut Transaction<'_, Postgres>,
    repo_id: i64,
    feature: Option<i64>,
    entries: &[Entry],
) -> Result<()> {
    sqlx::query(
        "delete from requirements where repo_id = $1 and feature_id is not distinct from $2",
    )
    .bind(repo_id)
    .bind(feature)
    .execute(&mut **tx)
    .await?;
    for e in entries {
        sqlx::query(
            "insert into requirements (repo_id, feature_id, id, title, text, file, str_id) \
             values ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(repo_id)
        .bind(feature)
        .bind(e.id.to_string())
        .bind(&e.title)
        .bind(&e.text)
        .bind(&e.file)
        .bind(&e.str_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn replace_links(
    tx: &mut Transaction<'_, Postgres>,
    feature: i64,
    ids: &BTreeSet<Id>,
) -> Result<()> {
    sqlx::query("delete from feature_requirements where feature_id = $1")
        .bind(feature)
        .execute(&mut **tx)
        .await?;
    for id in ids {
        sqlx::query(
            "insert into feature_requirements (feature_id, requirement_id) values ($1, $2)",
        )
        .bind(feature)
        .bind(id.to_string())
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn store_head(
    tx: &mut Transaction<'_, Postgres>,
    repo_id: i64,
    feature: Option<i64>,
    head: &str,
) -> Result<()> {
    sqlx::query(
        "insert into requirement_heads (repo_id, feature_id, head) values ($1, $2, $3) \
         on conflict (repo_id, feature_id) do update set head = excluded.head",
    )
    .bind(repo_id)
    .bind(feature)
    .bind(head)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[derive(Clone, sqlx::FromRow)]
struct Row {
    id: String,
    title: String,
    text: String,
    file: String,
    str_id: Option<String>,
}

impl Row {
    fn serves(&self, id: &str) -> bool {
        self.str_id
            .as_deref()
            .is_some_and(|s| s.split(',').any(|x| x == id))
    }
}

/// The requirement `id` of a repository; `None` when the copy has none.
pub async fn read(pool: &PgPool, repo_id: i64, id: &str) -> Result<Option<Requirement>> {
    // The default branch's entry wins, then that of the feature it is from.
    let rows: Vec<Row> = sqlx::query_as(
        "select r.id, r.title, r.text, r.file, r.str_id from requirements r \
         left join feature_ids i on i.feature_id = r.feature_id \
             and i.kind = split_part(r.id, '-', 1) \
             and split_part(r.id, '-', 2)::bigint between i.first and i.first + i.count - 1 \
         where r.repo_id = $1 \
         order by r.feature_id is not null, i.feature_id is null, r.feature_id",
    )
    .bind(repo_id)
    .fetch_all(pool)
    .await?;
    let mut copy: BTreeMap<&str, &Row> = BTreeMap::new();
    for r in &rows {
        copy.entry(&r.id).or_insert(r);
    }
    let (Some(row), Some(parsed)) = (copy.get(id), Id::parse(id)) else {
        return Ok(None);
    };

    // A StR links the SYS that name it, a SYS the StR it names.
    let mut links: Vec<Id> = match parsed.kind {
        Kind::Str => copy
            .values()
            .filter(|r| r.serves(id))
            .filter_map(|r| Id::parse(&r.id))
            .collect(),
        _ => row
            .str_id
            .iter()
            .flat_map(|s| s.split(','))
            .filter_map(Id::parse)
            .collect(),
    };
    links.sort();
    let links: Vec<String> = links.iter().map(Id::to_string).collect();

    let mut built = vec![id.to_owned()];
    if parsed.kind == Kind::Str {
        built.extend(links.iter().cloned());
    }
    let stories: Vec<(i32, i32, String, String)> = sqlx::query_as(
        "select f.issue_number, coalesce(s.n, s.position), s.story_id, s.state \
         from stories s join features f on f.id = s.feature_id \
         where f.repo_id = $1 and s.builds && $2 order by 1, 2",
    )
    .bind(repo_id)
    .bind(&built)
    .fetch_all(pool)
    .await?;
    let stories: Vec<RequirementStory> = stories
        .into_iter()
        .map(|(feature, n, slug, state)| RequirementStory {
            feature,
            n,
            slug,
            state,
        })
        .collect();

    // It is from the feature in whose reserved block its number lies.
    let source: Option<(i32, String, Option<String>)> = sqlx::query_as(
        "select f.issue_number, f.state, f.resume_state from feature_ids i \
         join features f on f.id = i.feature_id \
         where f.repo_id = $1 and i.kind = $2 and $3 between i.first and i.first + i.count - 1",
    )
    .bind(repo_id)
    .bind(crate::ids::kind_label(parsed.kind))
    .bind(i64::from(parsed.n))
    .fetch_optional(pool)
    .await?;

    // Whether an accepted feature reuses it: a link from outside its own block.
    let reused: bool = sqlx::query_scalar(
        "select exists (select 1 from feature_requirements l \
         join features f on f.id = l.feature_id \
         where f.repo_id = $1 and f.state = $2 and l.requirement_id = $3 \
             and not exists (select 1 from feature_ids i where i.feature_id = f.id \
                 and i.kind = $4 and $5 between i.first and i.first + i.count - 1))",
    )
    .bind(repo_id)
    .bind(State::Accepted.as_str())
    .bind(id)
    .bind(crate::ids::kind_label(parsed.kind))
    .bind(i64::from(parsed.n))
    .fetch_one(pool)
    .await?;

    let status = status(&stories, source.as_ref(), reused)?;
    Ok(Some(Requirement {
        id: row.id.clone(),
        title: row.title.clone(),
        text: row.text.clone(),
        links,
        stories,
        feature: source.map(|s| s.0),
        file: row.file.clone(),
        status,
    }))
}

/// arc42 08 "When a requirement is fulfilled". `source` is the issue, state and
/// resume state of the feature it is from; `reused` says that an accepted
/// feature reuses it.
fn status(
    stories: &[RequirementStory],
    source: Option<&(i32, String, Option<String>)>,
    reused: bool,
) -> Result<Status> {
    if !stories.is_empty() {
        let shipped = stories
            .iter()
            .filter(|s| s.state == SHIPPED || s.state == SATISFIED)
            .count();
        return Ok(if shipped == stories.len() {
            Status::Fulfilled
        } else {
            Status::NotYet {
                shipped,
                stories: stories.len(),
            }
        });
    }
    if reused {
        return Ok(Status::Fulfilled);
    }
    let Some((_, state, resume)) = source else {
        return Ok(Status::NoStoryYet);
    };
    let mut state = State::parse(state)?;
    if state == State::Exception
        && let Some(resume) = resume
    {
        state = State::parse(resume)?;
    }
    Ok(match state {
        State::Idea | State::Shaped | State::IntentOk | State::Designed | State::Cut => {
            Status::Proposed
        }
        _ => Status::NoStoryYet,
    })
}
