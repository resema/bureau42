//! Read one issue: its text, author, state and changes (#209, SYS-153,
//! SYS-154). It reads one answer of GitHub and writes nothing.

use crate::Gh;
use anyhow::{Context, Result, bail};
use serde_json::Value;

/// The one query. `state` has another type on a pull request than on an issue,
/// so the two cannot share a name in one answer: it has an alias there.
const QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) { \
    repository(owner: $owner, name: $name) { issueOrPullRequest(number: $number) { \
    __typename \
    ... on Issue { title body state createdAt author { login } \
    labels(first: 100) { pageInfo { hasNextPage } nodes { name } } \
    userContentEdits(first: 100) { pageInfo { hasNextPage } nodes { editedAt editor { login } } } \
    timelineItems(itemTypes: [RENAMED_TITLE_EVENT], first: 100) { pageInfo { hasNextPage } \
    nodes { ... on RenamedTitleEvent { createdAt actor { login } } } } } \
    ... on PullRequest { title body pullRequestState: state createdAt author { login } \
    labels(first: 100) { pageInfo { hasNextPage } nodes { name } } \
    userContentEdits(first: 100) { pageInfo { hasNextPage } nodes { editedAt editor { login } } } \
    timelineItems(itemTypes: [RENAMED_TITLE_EVENT], first: 100) { pageInfo { hasNextPage } \
    nodes { ... on RenamedTitleEvent { createdAt actor { login } } } } } } } }";

/// What a change changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Title,
    Body,
}

/// One change of the title or the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub part: Part,
    /// As GitHub gives it: `YYYY-MM-DDTHH:MM:SSZ`.
    pub at: String,
    /// The login; `None` when GitHub does not name who changed it.
    pub editor: Option<String>,
}

/// One issue or pull request, as one answer of GitHub shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub title: String,
    /// Raw, as GitHub stores it.
    pub body: String,
    /// The login; `None` when GitHub names no author.
    pub author: Option<String>,
    pub open: bool,
    pub pull_request: bool,
    /// As GitHub gives it: `YYYY-MM-DDTHH:MM:SSZ`.
    pub created_at: String,
    pub labels: Vec<String>,
    /// Body edits and title renames.
    pub changes: Vec<Change>,
    /// `false` when there are more changes than were read.
    pub complete: bool,
}

/// Read issue `number` of `repo` (`owner/name`).
pub async fn read(gh: &Gh, repo: &str, number: i32) -> Result<Issue> {
    let (owner, name) = repo
        .split_once('/')
        .with_context(|| format!("repository {repo} is not `owner/name`"))?;
    let mut args = Gh::api_args(
        "POST",
        "graphql",
        &[("query", QUERY), ("owner", owner), ("name", name)],
    );
    // `-F` sends a number as a number; `-f` would send a string.
    args.extend(["-F".into(), format!("number={number}")]);
    let answer = gh.output(&args).await?;
    parse(&answer).with_context(|| format!("cannot read issue #{number} of {repo}"))
}

/// The issue in GitHub's answer. A part that is missing is an error, so that
/// nothing unread passes as empty or complete.
fn parse(answer: &str) -> Result<Issue> {
    let v: Value = serde_json::from_str(answer).context("the answer is not JSON")?;
    if let Some(errors) = v.get("errors") {
        bail!("GitHub answered with errors: {errors}");
    }
    let issue = &v["data"]["repository"]["issueOrPullRequest"];
    let pull_request = match issue["__typename"].as_str() {
        Some("Issue") => false,
        Some("PullRequest") => true,
        _ => bail!("the answer holds no issue"),
    };
    let state = issue
        .get("pullRequestState")
        .unwrap_or(&issue["state"])
        .as_str()
        .context("the answer lacks `state`")?;

    let (labels, _) = connection(issue, "labels")?;
    let (edits, more_edits) = connection(issue, "userContentEdits")?;
    let (renames, more_renames) = connection(issue, "timelineItems")?;

    let mut changes = Vec::new();
    for e in edits {
        changes.push(Change {
            part: Part::Body,
            at: text(e, "editedAt")?,
            editor: login(&e["editor"]),
        });
    }
    for e in renames {
        changes.push(Change {
            part: Part::Title,
            at: text(e, "createdAt")?,
            editor: login(&e["actor"]),
        });
    }

    Ok(Issue {
        title: text(issue, "title")?,
        body: text(issue, "body")?,
        author: login(&issue["author"]),
        open: state == "OPEN",
        pull_request,
        created_at: text(issue, "createdAt")?,
        labels: labels
            .iter()
            .map(|l| text(l, "name"))
            .collect::<Result<_>>()?,
        changes,
        complete: !more_edits && !more_renames,
    })
}

/// The entries of the list `field`, and whether GitHub has more of them.
fn connection<'a>(issue: &'a Value, field: &str) -> Result<(&'a [Value], bool)> {
    let list = &issue[field];
    let nodes = list["nodes"]
        .as_array()
        .with_context(|| format!("the answer lacks `{field}`"))?;
    let more = list["pageInfo"]["hasNextPage"]
        .as_bool()
        .with_context(|| format!("the answer does not say whether `{field}` goes on"))?;
    Ok((nodes, more))
}

fn text(v: &Value, field: &str) -> Result<String> {
    v[field]
        .as_str()
        .map(String::from)
        .with_context(|| format!("the answer lacks `{field}`"))
}

/// The login of an account; `None` for a `null` one.
fn login(account: &Value) -> Option<String> {
    account["login"].as_str().map(String::from)
}
