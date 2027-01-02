//! The fixed rules for what stays with the owner (F179 story `rules`).

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// The case of an open item, as far as the rules tell them apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Case {
    Intent,
    Cut,
    /// An open question, with the file it stands in.
    Question {
        file: String,
    },
    ProtectedPath,
    Deploy,
    Retry,
    Permission,
}

/// What happened to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    Modified,
    Removed,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    /// The old path of a rename.
    pub previous: Option<String>,
    pub change: Change,
    /// The content after the change; `None` when it was not read.
    pub content: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    pub files: Vec<ChangedFile>,
    /// False when the list was cut: there may be more files.
    pub complete: bool,
}

/// Why an item stays with the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    /// It adds or changes an ADR or a stakeholder requirement.
    AdrOrStr,
    /// The risk of losing data is high.
    DataLoss,
    /// A protected-path merge that touches a protected file.
    ProtectedFile,
    /// A protected-path merge outside bureau42's own repository.
    OtherRepository,
}

const ADR_OR_STR_FILES: &[&str] = &[
    "docs/arc42/09-decisions/**",
    "docs/requirements/stakeholder.md",
];

const MIGRATION_FILES: &[&str] = &["crates/*/migrations/**"];

/// Every glob of `ask` in `bureau42.toml` (owner, 2026-12-30) but the ADRs and the stakeholder
/// requirements, which wait under their own rule (`ADR_OR_STR_FILES`): auto mode never approves a
/// change to a protected path, its own rules included.
const PROTECTED_FILES: &[&str] = &[
    // CI, the policy and the rules for agents.
    "bureau42.toml",
    ".github/**",
    "**/AGENTS.md",
    "**/CLAUDE.md",
    "**/.claude/**",
    "playbooks/**",
    // What a run and the build are made of.
    "images/**",
    "compose.yaml",
    "scripts/**",
    ".config/**",
    ".cargo/**",
    "rust-toolchain.toml",
    "**/Cargo.toml",
    "Cargo.lock",
    "**/build.rs",
    "crates/*/migrations/**",
    // The merge queue and the owner's answer.
    "crates/b42-queue/**",
    // Auto mode's own rules.
    "crates/b42-auto/**",
    "crates/b42-inbox/src/store.rs",
    "crates/b42-wire/src/queue.rs",
    // The proof rules and what reads CI for them.
    "crates/b42-bug/src/policy.rs",
    "crates/b42-bug/src/testid.rs",
    "crates/b42-bug/src/stubs.rs",
    "crates/b42-bug/src/junit.rs",
    "crates/b42-bug/src/lane.rs",
    "crates/b42-bug/src/handoff.rs",
    "crates/b42-feature/src/story.rs",
    "crates/b42-feature/src/accept.rs",
    "crates/b42-feature/src/rebase.rs",
    "crates/b42-wire/src/github.rs",
    // Isolation of the runs.
    "crates/b42-confined/**",
    "crates/b42-runner/src/trusted.rs",
    "crates/b42-runner/src/runtime.rs",
    "crates/b42-runner/src/workspace.rs",
    "crates/b42-runner/src/permission.rs",
    "crates/b42-agent-claude/src/launch.rs",
    "crates/b42-agent-claude/src/permission.rs",
    "crates/b42-wire/src/agent.rs",
    "crates/b42-testdb/**",
    // Deploy and supervisor.
    "crates/b42/src/deploy*",
    "crates/b42/src/release*",
    "crates/b42/src/supervise*",
    "crates/b42-wire/src/deploy*",
    "crates/b42-store/src/hold.rs",
    // The live database's password.
    "crates/b42-store/src/database.rs",
    "crates/b42-store/src/keychain.rs",
    "crates/b42-store/src/rotate.rs",
];

const DATA_LOSS_FILES: &[&str] = &[
    "crates/b42/src/deploy*",
    "crates/b42/src/release*",
    "crates/b42/src/supervise*",
    // Dump, restore and drop database, the rehearsal of a deploy, and the hand install (SYS-93).
    "crates/b42/src/target.rs",
    "crates/b42/src/rehearsal.rs",
    "crates/b42/src/install.rs",
    "crates/b42-wire/src/deploy*",
    "crates/b42-store/src/**",
    "crates/b42d/src/main.rs",
    "crates/b42/src/main.rs",
    "compose.yaml",
];

static ADR_OR_STR: LazyLock<GlobSet> = LazyLock::new(|| globs(ADR_OR_STR_FILES));
static MIGRATIONS: LazyLock<GlobSet> = LazyLock::new(|| globs(MIGRATION_FILES));
static PROTECTED: LazyLock<GlobSet> = LazyLock::new(|| globs(PROTECTED_FILES));
static DATA_LOSS: LazyLock<GlobSet> = LazyLock::new(|| globs(DATA_LOSS_FILES));

/// Without regard to case, and otherwise as `ask` of `bureau42.toml` is matched.
fn globs(patterns: &[&str]) -> GlobSet {
    let mut set = GlobSetBuilder::new();
    for pattern in patterns {
        let glob = GlobBuilder::new(pattern).case_insensitive(true).build();
        set.add(glob.expect("a constant glob"));
    }
    set.build().expect("constant globs")
}

/// The rules that leave the item to the owner; empty when none does. `changes` is `None` when the
/// list of changed files cannot be read.
pub fn holds(case: &Case, own_repository: bool, changes: Option<&Changes>) -> BTreeSet<Rule> {
    // A rule over the files hits when one file does, or when not all files are known.
    let any = |hit: &dyn Fn(&ChangedFile) -> bool| {
        changes.is_none_or(|c| !c.complete || c.files.iter().any(hit))
    };
    let adr_or_str = || any(&|f| touches(f, &ADR_OR_STR));
    let data_loss = || any(&loses_data);

    let mut held = BTreeSet::new();
    let mut hold = |rule, hit: bool| {
        if hit {
            held.insert(rule);
        }
    };
    match case {
        Case::Intent | Case::Cut => hold(Rule::AdrOrStr, adr_or_str()),
        Case::Question { file } => hold(Rule::AdrOrStr, ADR_OR_STR.is_match(file)),
        Case::Deploy => hold(Rule::DataLoss, data_loss()),
        Case::ProtectedPath => {
            hold(Rule::AdrOrStr, adr_or_str());
            hold(Rule::DataLoss, data_loss());
            if own_repository {
                hold(Rule::ProtectedFile, any(&|f| touches(f, &PROTECTED)));
            } else {
                hold(Rule::OtherRepository, true);
            }
        }
        Case::Retry | Case::Permission => {}
    }
    held
}

/// The protected files, as globs.
pub fn protected_files() -> &'static [&'static str] {
    PROTECTED_FILES
}

/// The ADRs and the stakeholder requirements, as globs: a change to one waits for the owner
/// under its own rule, `AdrOrStr`.
pub fn adr_or_str_files() -> &'static [&'static str] {
    ADR_OR_STR_FILES
}

/// The files whose change is a high risk of losing data, as globs. Migrations are not listed:
/// their content is judged.
pub fn data_loss_files() -> &'static [&'static str] {
    DATA_LOSS_FILES
}

/// Whether the file, or the old path of a rename, is one of `set`.
fn touches(file: &ChangedFile, set: &GlobSet) -> bool {
    set.is_match(&file.path) || file.previous.as_ref().is_some_and(|p| set.is_match(p))
}

fn loses_data(file: &ChangedFile) -> bool {
    if touches(file, &DATA_LOSS) {
        return true;
    }
    if !touches(file, &MIGRATIONS) {
        return false;
    }
    // An existing migration must not change; a new one passes on what it says.
    file.change != Change::Added || !file.content.as_deref().is_some_and(only_adds)
}

#[derive(Debug, PartialEq, Eq)]
enum Token {
    /// A keyword or a plain name, in lower case.
    Word(String),
    /// A string, a quoted name or a dollar-quoted body.
    Quoted,
    Symbol(char),
}

/// Whether every statement only creates a table or an index, or adds columns that are nullable or
/// have a default. What cannot be read as one of these does not.
fn only_adds(sql: &str) -> bool {
    tokens(sql).is_some_and(|tokens| {
        split(&tokens, ';')
            .is_some_and(|statements| statements.iter().all(|s| s.is_empty() || adds(s)))
    })
}

fn adds(statement: &[Token]) -> bool {
    if let Some(rest) = after(statement, &["create", "index"])
        .or_else(|| after(statement, &["create", "unique", "index"]))
    {
        return !rest.is_empty();
    }
    if let Some(rest) = after(statement, &["create", "table"]) {
        return creates_table(rest);
    }
    let Some(rest) = after(statement, &["alter", "table"]) else {
        return false;
    };
    let rest = after(rest, &["if", "exists"]).unwrap_or(rest);
    let rest = after(rest, &["only"]).unwrap_or(rest);
    split(after_name(rest), ',').is_some_and(|clauses| clauses.iter().all(|c| adds_column(c)))
}

/// `rest` follows `create table`. A list of columns, and no query that fills the table.
fn creates_table(rest: &[Token]) -> bool {
    let rest = after(rest, &["if", "not", "exists"]).unwrap_or(rest);
    let definition = after_name(rest);
    definition.first() == Some(&Token::Symbol('(')) && !top_level(definition).contains(&Some("as"))
}

/// One clause of an `alter table`.
fn adds_column(clause: &[Token]) -> bool {
    let Some(rest) = after(clause, &["add"]) else {
        return false;
    };
    let rest = match after(rest, &["column"]) {
        Some(rest) => rest,
        // Without `column`, these words start a table constraint.
        None if matches!(rest.first(), Some(Token::Word(w)) if matches!(
            w.as_str(),
            "constraint" | "primary" | "unique" | "check" | "foreign" | "exclude"
        )) =>
        {
            return false;
        }
        None => rest,
    };
    let rest = after(rest, &["if", "not", "exists"]).unwrap_or(rest);
    let Some((_name, definition)) = rest.split_first() else {
        return false;
    };
    let words = top_level(definition);
    let pair = |a, b| words.windows(2).any(|w| w == [Some(a), Some(b)]);
    // `on delete set default` is what a reference does, not a default of the column.
    let defaulted = words
        .iter()
        .enumerate()
        .any(|(i, w)| *w == Some("default") && (i == 0 || words[i - 1] != Some("set")));
    defaulted || !(pair("not", "null") || pair("primary", "key"))
}

/// What follows `words`, when `tokens` starts with them.
fn after<'a>(tokens: &'a [Token], words: &[&str]) -> Option<&'a [Token]> {
    let (start, rest) = tokens.split_at_checked(words.len())?;
    start
        .iter()
        .zip(words)
        .all(|(t, word)| matches!(t, Token::Word(w) if w == word))
        .then_some(rest)
}

/// What follows the name, with or without a schema, that `tokens` starts with.
fn after_name(tokens: &[Token]) -> &[Token] {
    let mut rest = tokens.get(1..).unwrap_or_default();
    while rest.first() == Some(&Token::Symbol('.')) {
        rest = rest.get(2..).unwrap_or_default();
    }
    rest
}

/// The tokens outside all parentheses, `None` for each that is not a word.
fn top_level(tokens: &[Token]) -> Vec<Option<&str>> {
    let mut depth = 0usize;
    let mut found = Vec::new();
    for token in tokens {
        match token {
            Token::Symbol('(') => depth += 1,
            Token::Symbol(')') => depth = depth.saturating_sub(1),
            Token::Word(word) if depth == 0 => found.push(Some(word.as_str())),
            _ if depth == 0 => found.push(None),
            _ => {}
        }
    }
    found
}

/// The parts between each `separator` outside parentheses; `None` when these do not balance.
fn split(tokens: &[Token], separator: char) -> Option<Vec<&[Token]>> {
    let (mut depth, mut start) = (0usize, 0);
    let mut parts = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        match token {
            Token::Symbol('(') => depth += 1,
            Token::Symbol(')') => depth = depth.checked_sub(1)?,
            Token::Symbol(c) if *c == separator && depth == 0 => {
                parts.push(&tokens[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&tokens[start..]);
    (depth == 0).then_some(parts)
}

/// The tokens of SQL as Postgres reads them, without comments; `None` when a comment or a quote
/// does not end.
fn tokens(sql: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = sql.chars().collect();
    let at = |i: usize| chars.get(i).copied();
    let in_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut tokens = Vec::new();
    let mut i = 0;
    while let Some(c) = at(i) {
        let next = at(i + 1);
        if c.is_whitespace() {
            i += 1;
        } else if c == '-' && next == Some('-') {
            while at(i).is_some_and(|c| c != '\n' && c != '\r') {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            // Block comments nest.
            let mut depth = 0usize;
            loop {
                match (at(i)?, at(i + 1)) {
                    ('/', Some('*')) => (depth, i) = (depth + 1, i + 2),
                    ('*', Some('/')) => (depth, i) = (depth - 1, i + 2),
                    _ => i += 1,
                }
                if depth == 0 {
                    break;
                }
            }
        } else if matches!(c, '\'' | '"') || (matches!(c, 'e' | 'E') && next == Some('\'')) {
            // In `e'…'` a backslash takes the next character with it.
            let escapes = matches!(c, 'e' | 'E');
            i += usize::from(escapes);
            let quote = at(i)?;
            i += 1;
            loop {
                let c = at(i)?;
                if escapes && c == '\\' {
                    i += 2;
                } else if c != quote {
                    i += 1;
                } else if at(i + 1) == Some(quote) {
                    i += 2;
                } else {
                    i += 1;
                    break;
                }
            }
            tokens.push(Token::Quoted);
        } else if let Some(tag) = dollar_tag(&chars[i..]) {
            let body = i + tag.len();
            let end = (body..chars.len()).find(|&j| chars[j..].starts_with(tag))?;
            i = end + tag.len();
            tokens.push(Token::Quoted);
        } else if in_word(c) {
            let start = i;
            while at(i).is_some_and(|c| in_word(c) || c == '$') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            tokens.push(Token::Word(word.to_ascii_lowercase()));
        } else {
            tokens.push(Token::Symbol(c));
            i += 1;
        }
    }
    Some(tokens)
}

/// The `$tag$` or `$$` that `chars` starts with.
fn dollar_tag(chars: &[char]) -> Option<&[char]> {
    let (&first, rest) = chars.split_first()?;
    let end = rest
        .iter()
        .position(|&c| !(c.is_alphanumeric() || c == '_'))?;
    let is_tag = first == '$' && rest[end] == '$' && !rest[0].is_ascii_digit();
    is_tag.then(|| &chars[..end + 2])
}
