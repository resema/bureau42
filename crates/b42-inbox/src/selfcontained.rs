//! The rule behind SYS-30: an inbox item holds all the owner needs to decide it and
//! sends the owner nowhere else. One assertion, shared by the tests of every item kind.

/// Strings that make an item body point the owner elsewhere.
const POINTERS: [&str; 6] = [
    "http",
    "github.com",
    "/pull/",
    "see the PR",
    "open the ",
    "Document:",
];

/// The first pointer in `body`, if any.
pub fn find_pointer(body: &str) -> Option<&'static str> {
    POINTERS.into_iter().find(|p| body.contains(p))
}

/// Panics when `body` refers the owner to GitHub, a link or a document (SYS-30).
pub fn assert_self_contained(body: &str) {
    if let Some(p) = find_pointer(body) {
        panic!("the inbox body points the owner elsewhere ({p:?}):\n{body}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_found_and_plain_text_is_not() {
        assert_eq!(find_pointer("see https://x.y"), Some("http"));
        assert_eq!(find_pointer("Pull request #5 is merged."), None);
        assert_self_contained("approve: Design runs next");
    }

    #[test]
    #[should_panic(expected = "points the owner elsewhere")]
    fn the_assertion_panics_on_a_link() {
        assert_self_contained("read https://github.com/o/r/pull/1");
    }
}
