//! `b42 feature "<text>"` (SYS-16): open a GitHub issue labelled `feature`.

use crate::forge::{Forge, NewIssue};
use anyhow::Result;
use sqlx::PgPool;

pub const FEATURE_LABEL: &str = "feature";

/// Longest issue title; the rest of a long first line goes to the body.
const TITLE_MAX: usize = 100;

/// Split the text into an issue title (its first line, shortened) and body
/// (the whole text when the title is not all of it).
pub fn title_and_body(text: &str) -> (String, String) {
    let text = text.trim();
    let first = text.lines().next().unwrap_or("").trim();
    let title: String = first.chars().take(TITLE_MAX).collect();
    let body = if title == text { "" } else { text };
    (title, body.to_owned())
}

/// Open the issue; `repo` is `owner/name`.
pub fn open(forge: &dyn Forge, repo: &str, text: &str) -> Result<NewIssue> {
    let (title, body) = title_and_body(text);
    if title.is_empty() {
        return crate::refuse("the feature text is empty");
    }
    forge.ensure_label(repo, FEATURE_LABEL)?;
    forge.create_issue(repo, &title, &body, FEATURE_LABEL)
}

/// File a new idea, for `b42 feature "<text>"` and the pane's `i`. With a
/// milestone (and the database to write it in), the feature is recorded and put
/// into that milestone too.
pub async fn new_idea(
    forge: &dyn Forge,
    repo: &str,
    text: &str,
    milestone: Option<(&PgPool, i64)>,
) -> Result<NewIssue> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sys16_short_text_is_the_title_only() {
        assert_eq!(
            title_and_body(" Export as CSV \n"),
            ("Export as CSV".into(), String::new())
        );
    }

    #[test]
    fn sys16_longer_text_keeps_everything_in_the_body() {
        let (t, b) = title_and_body("Export\n\nas CSV, with a header");
        assert_eq!(t, "Export");
        assert_eq!(b, "Export\n\nas CSV, with a header");
    }

    #[test]
    fn sys16_a_long_first_line_is_cut_for_the_title() {
        let text = "x".repeat(150);
        let (t, b) = title_and_body(&text);
        assert_eq!(t.len(), 100);
        assert_eq!(b, text);
    }
}
