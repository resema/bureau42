//! Playbooks: the prompt of a step type, kept in `playbooks/*.md` and built
//! into the binary. A playbook holds named placeholders (`{issue}`) and
//! sections introduced by a `<!-- section: NAME -->` line; text before the
//! first section line is not part of the prompt.

use anyhow::{Result, bail};

pub const REPRODUCE: &str = include_str!("../../../playbooks/reproduce.md");
pub const FIX: &str = include_str!("../../../playbooks/fix.md");

const MARK_START: &str = "<!-- section: ";
const MARK_END: &str = " -->";

/// The text of section `name`: from the line after its marker to the next
/// marker (or the end).
pub fn section<'a>(playbook: &'a str, name: &str) -> Result<&'a str> {
    let mut found: Option<usize> = None;
    let mut pos = 0;
    for line in playbook.split_inclusive('\n') {
        let end = pos + line.len();
        let t = line.trim_end();
        if let Some(n) = t
            .strip_prefix(MARK_START)
            .and_then(|r| r.strip_suffix(MARK_END))
        {
            if let Some(start) = found {
                return Ok(&playbook[start..pos]);
            }
            if n == name {
                found = Some(end);
            }
        }
        pos = end;
    }
    match found {
        Some(start) => Ok(&playbook[start..]),
        None => bail!("playbook has no section '{name}'"),
    }
}

/// Fill every `{name}` of `template` from `vars`. A placeholder without a
/// value is an error. Values are inserted as they are, never scanned again.
pub fn render(template: &str, vars: &[(&str, &str)]) -> Result<String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let name_len = after
            .find(|c: char| !(c.is_ascii_lowercase() || c == '_'))
            .unwrap_or(after.len());
        if name_len > 0 && after[name_len..].starts_with('}') {
            let name = &after[..name_len];
            match vars.iter().find(|(k, _)| *k == name) {
                Some((_, v)) => out.push_str(v),
                None => bail!("unknown placeholder {{{name}}}"),
            }
            rest = &after[name_len + 1..];
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_are_cut_at_the_marker_lines() {
        let src = "pre\n<!-- section: a -->\nA1\nA2\n<!-- section: b -->\nB\n";
        assert_eq!(section(src, "a").unwrap(), "A1\nA2\n");
        assert_eq!(section(src, "b").unwrap(), "B\n");
        assert!(section(src, "c").is_err());
    }

    #[test]
    fn render_fills_placeholders_once() {
        let out = render("x {a} {b}\n", &[("a", "{b}"), ("b", "2")]).unwrap();
        assert_eq!(out, "x {b} 2\n");
    }

    #[test]
    fn unknown_placeholders_are_refused() {
        let e = render("hello {who}", &[("a", "1")]).unwrap_err();
        assert!(e.to_string().contains("{who}"));
    }

    #[test]
    fn other_braces_stay_literal() {
        assert_eq!(render("a { b } {} {A}", &[]).unwrap(), "a { b } {} {A}");
    }

    #[test]
    fn the_embedded_playbooks_render_with_no_placeholder_left() {
        let vars = [
            ("issue", "Bug #1: t\n\nbody"),
            ("test", "pytest"),
            ("test_paths", "tests/**"),
            ("n", "1"),
            ("title", "t"),
            ("previous_attempt", "why"),
            ("failing_tests", "a::b"),
            ("max_lines", "200"),
            ("ci_output", "out"),
            ("handoff", "h.md"),
        ];
        for (pb, sections) in [
            (REPRODUCE, &["prompt", "retry"][..]),
            (FIX, &["prompt"][..]),
        ] {
            for s in sections {
                let out = render(section(pb, s).unwrap(), &vars).unwrap();
                assert!(!out.contains("{issue}") && !out.contains("{n}"), "{out}");
                let has_placeholder = out.match_indices('{').any(|(i, _)| {
                    out[i + 1..].find('}').is_some_and(|j| {
                        out[i + 1..i + 1 + j]
                            .chars()
                            .all(|c| c.is_ascii_lowercase() || c == '_')
                            && j > 0
                    })
                });
                assert!(!has_placeholder, "{out}");
            }
        }
    }

    #[test]
    fn an_embedded_playbook_with_an_unknown_placeholder_would_fail() {
        assert!(render(section(REPRODUCE, "prompt").unwrap(), &[]).is_err());
    }
}
