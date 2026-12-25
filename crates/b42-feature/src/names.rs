//! How the three levels are named on screen (ADR-0020 decision 3): milestone `M1`, feature
//! `F54` (the issue number), story `F54.2 <slug>` (its ordinal in the cut plan). Stored strings
//! such as Inbox subjects and branch names keep their own forms.

pub fn milestone(id: i64) -> String {
    format!("M{id}")
}

pub fn feature(issue: i32) -> String {
    format!("F{issue}")
}

pub fn story(issue: i32, n: i32, slug: &str) -> String {
    format!("F{issue}.{n} {slug}")
}

/// `M1 › F54 › F54.2 csv-export`; a feature without a milestone starts at `F54`.
pub fn path(milestone_id: Option<i64>, issue: i32, n: i32, slug: &str) -> String {
    let head = milestone_id.map_or(String::new(), |m| format!("{} › ", milestone(m)));
    format!("{head}{} › {}", feature(issue), story(issue, n, slug))
}

/// A feature argument of the CLI: `54` or `F54`.
pub fn parse_feature(text: &str) -> Result<i32, String> {
    let t = text.trim();
    t.strip_prefix(['F', 'f'])
        .unwrap_or(t)
        .parse()
        .map_err(|_| format!("{text:?} is not a feature number (54 or F54)"))
}

/// A milestone argument of the CLI: `1` or `M1`.
pub fn parse_milestone(text: &str) -> Result<i64, String> {
    let t = text.trim();
    t.strip_prefix(['M', 'm'])
        .unwrap_or(t)
        .parse()
        .map_err(|_| format!("{text:?} is not a milestone number (1 or M1)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sys57_names_and_paths() {
        assert_eq!(
            path(Some(1), 54, 2, "csv-export"),
            "M1 › F54 › F54.2 csv-export"
        );
        assert_eq!(path(None, 54, 2, "a"), "F54 › F54.2 a");
        assert_eq!(parse_feature("F54"), Ok(54));
        assert_eq!(parse_feature("54"), Ok(54));
        assert_eq!(parse_milestone("m2"), Ok(2));
        assert!(parse_feature("Fix it").is_err());
    }
}
