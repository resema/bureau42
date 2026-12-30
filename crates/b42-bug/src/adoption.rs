//! The rule of what bureau42 accepts from an issue (ADR-0065 decisions 1 to 5): pure, with no
//! database and no GitHub. Times are GitHub's, `YYYY-MM-DDTHH:MM:SSZ`.

pub use b42_store::adoptions::Adoption;

/// One change of an issue's title or body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub at: String,
    /// Who made it; `None` when GitHub names nobody.
    pub editor: Option<String>,
}

/// What the rule reads of an issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueText {
    pub title: String,
    pub body: String,
    /// `None` when the account is gone.
    pub author: Option<String>,
    pub created_at: String,
    /// The changes of title and body, in no particular order.
    pub changes: Vec<Change>,
    /// False when GitHub showed only a part of the history.
    pub complete: bool,
}

/// Whether bureau42 takes the issue's title and body.
pub fn accepted(issue: &IssueText, owner: &str, adoption: Option<&Adoption>) -> bool {
    if !issue.complete {
        return false;
    }
    let owners = |login: &Option<String>| {
        login
            .as_deref()
            .is_some_and(|l| l.eq_ignore_ascii_case(owner))
    };
    let Some(adopted) = adoption else {
        return owners(&issue.author) && issue.changes.iter().all(|c| owners(&c.editor));
    };
    // Times of one fixed form compare as text.
    let mut later = issue
        .changes
        .iter()
        .filter(|c| c.at > adopted.changed_at)
        .peekable();
    let edited = later.peek().is_some();
    later.all(|c| owners(&c.editor))
        && (edited || (issue.title == adopted.title && issue.body == adopted.body))
}
