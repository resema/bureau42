//! The fixed rules for what stays with the owner (F179 story `rules`).

use std::collections::BTreeSet;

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
    /// A protected-path merge that touches a file of SYS-94.
    ProtectedFile,
    /// A protected-path merge outside bureau42's own repository.
    OtherRepository,
}

/// The rules that leave the item to the owner; empty when none does. `changes` is `None` when the
/// list of changed files cannot be read.
pub fn holds(case: &Case, own_repository: bool, changes: Option<&Changes>) -> BTreeSet<Rule> {
    todo!()
}

/// The files of SYS-94, as globs.
pub fn protected_files() -> &'static [&'static str] {
    todo!()
}

/// The files whose change is a high risk of losing data, as globs. Migrations are not listed:
/// their content is judged.
pub fn data_loss_files() -> &'static [&'static str] {
    todo!()
}
