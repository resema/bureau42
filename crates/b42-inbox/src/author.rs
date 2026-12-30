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
    todo!()
}

/// The fingerprint of a pull request's whole diff: every changed path with its
/// blob at the head, `None` for a removed path (the old name of a rename too).
pub fn diff_fingerprint(files: &[(&str, Option<&str>)]) -> String {
    todo!()
}
