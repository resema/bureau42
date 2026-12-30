//! Who answered an item (F179, arc42 08 "Who answered"), and the fingerprint of
//! the diff bureau42 judged (ADR-0035 point 7).

/// The author of an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Author {
    Owner,
    /// bureau42 in auto mode, with the number of its record. A decision the
    /// owner kept reads as the owner's.
    Bureau42 {
        decision: i64,
        kept: bool,
    },
}

/// The words that name the author wherever an answer or note is passed on.
pub fn author_words(author: Author) -> String {
    match author {
        Author::Owner | Author::Bureau42 { kept: true, .. } => "the owner".into(),
        Author::Bureau42 { decision, .. } => format!("{UNCONFIRMED}, decision {decision}"),
    }
}

const UNCONFIRMED: &str = "bureau42 in auto mode, unconfirmed (ASSUMPTION)";

/// Who answered an item, as its row and record say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    /// The words of [`author_words`].
    pub words: String,
    /// bureau42 answered and the owner has not kept the decision.
    pub unconfirmed: bool,
}

/// `answered_by` is the column of the item's row; `decision` and `review` are the number and
/// review of its record. Without a record bureau42's words lack the number.
pub fn answered(answered_by: &str, decision: Option<i64>, review: Option<&str>) -> Answered {
    let kept = review == Some("kept");
    let unconfirmed = answered_by == "bureau42" && !kept;
    let words = match decision {
        _ if !unconfirmed => author_words(Author::Owner),
        Some(decision) => author_words(Author::Bureau42 { decision, kept }),
        None => UNCONFIRMED.into(),
    };
    Answered { words, unconfirmed }
}

/// The fingerprint of a pull request's whole diff: every changed path with its
/// blob at the head, `None` for a removed path (the old name of a rename too).
pub fn diff_fingerprint(files: &[(&str, Option<&str>)]) -> String {
    let mut files = files.to_vec();
    files.sort_unstable();
    // JSON, so that no path can read as two entries.
    serde_json::json!(files).to_string()
}
