//! Migration numbers (bug #173): work built in parallel takes the same next free number. The
//! queue gives the later one a new number; this module holds the rules, the engine applies them.
//!
//! ASSUMPTION: a migration is a file `<...>/migrations/<digits>_<name>.sql`; each such folder
//! has its own numbers. A `.up.sql` and a `.down.sql` of one name are one migration.

use std::collections::{BTreeMap, BTreeSet};

struct Migration<'a> {
    dir: &'a str,
    digits: &'a str,
    number: u64,
    /// What follows `<digits>_`.
    rest: &'a str,
}

impl Migration<'_> {
    /// The name without what tells the two halves of a reversible migration apart.
    fn stem(&self) -> &str {
        let name = self.rest.strip_suffix(".sql").unwrap_or(self.rest);
        name.strip_suffix(".up")
            .or_else(|| name.strip_suffix(".down"))
            .unwrap_or(name)
    }
}

fn parse(path: &str) -> Option<Migration<'_>> {
    let (dir, file) = path.rsplit_once('/')?;
    if dir.rsplit('/').next() != Some("migrations") || !file.ends_with(".sql") {
        return None;
    }
    let (digits, rest) = file.split_once('_')?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(Migration {
        dir,
        digits,
        number: digits.parse().ok()?,
        rest,
    })
}

pub(crate) fn is_migration(path: &str) -> bool {
    parse(path).is_some()
}

/// The migrations of `head` that main does not have, by folder, in the order they apply.
fn by_folder<'a>(added: &'a BTreeSet<String>) -> BTreeMap<&'a str, Vec<(&'a str, Migration<'a>)>> {
    let mut folders: BTreeMap<&str, Vec<(&str, Migration)>> = BTreeMap::new();
    for path in added {
        if let Some(m) = parse(path) {
            folders.entry(m.dir).or_default().push((path, m));
        }
    }
    for list in folders.values_mut() {
        list.sort_by(|(_, a), (_, b)| (a.number, a.stem()).cmp(&(b.number, b.stem())));
    }
    folders
}

/// The new names, as (old path, new path). A migration on main is never renamed: only `added`
/// ones move. From the first whose number main has, all later ones of the folder move too, so
/// that they keep their order.
pub(crate) fn plan(
    added: &BTreeSet<String>,
    main: &BTreeMap<String, String>,
    head: &BTreeMap<String, String>,
) -> Vec<(String, String)> {
    let mut renames = Vec::new();
    for (dir, list) in by_folder(added) {
        // Main's migrations of this folder that the pull request leaves where they are.
        let taken: BTreeSet<u64> = main
            .keys()
            .filter(|p| head.contains_key(*p))
            .filter_map(|p| parse(p))
            .filter(|m| m.dir == dir)
            .map(|m| m.number)
            .collect();
        let Some(first) = list.iter().position(|(_, m)| taken.contains(&m.number)) else {
            continue;
        };
        let mut last = taken
            .last()
            .copied()
            .into_iter()
            .chain(list[..first].iter().map(|(_, m)| m.number))
            .max()
            .unwrap_or(0);
        let mut previous = None;
        for (path, m) in &list[first..] {
            let key = (m.number, m.stem());
            if previous != Some(key) {
                last = last.saturating_add(1);
                previous = Some(key);
            }
            let width = m.digits.len();
            let new = format!("{dir}/{last:0width$}_{}", m.rest);
            if new != *path {
                renames.push(((*path).to_owned(), new));
            }
        }
    }
    renames
}

/// The added migrations with their number replaced by their place among the added ones of
/// their folder: what stays the same when only the numbers change.
pub(crate) fn unnumbered(added: &BTreeSet<String>) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    for (dir, list) in by_folder(added) {
        let mut place = 0;
        let mut previous = None;
        for (path, m) in &list {
            let key = (m.number, m.stem());
            if previous != Some(key) {
                place += 1;
                previous = Some(key);
            }
            names.insert((*path).to_owned(), format!("{dir}/#{place}_{}", m.rest));
        }
    }
    names
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// `text` with the old file names replaced by the new ones; `None` when it names none. One
/// pass, so a new name that equals another old one is not replaced again.
pub(crate) fn rewrite(text: &str, renames: &[(String, String)]) -> Option<String> {
    let names: Vec<(&str, &str)> = renames
        .iter()
        .map(|(old, new)| (file_name(old), file_name(new)))
        .collect();
    let mut out = String::new();
    let (mut copied, mut skip, mut before) = (0, 0, None::<char>);
    for (i, c) in text.char_indices() {
        if i >= skip
            && !before.is_some_and(|b| b.is_ascii_alphanumeric())
            && let Some((old, new)) = names.iter().find(|(old, _)| text[i..].starts_with(old))
        {
            out.push_str(&text[copied..i]);
            out.push_str(new);
            copied = i + old.len();
            skip = copied;
        }
        before = Some(c);
    }
    (copied > 0).then(|| out + &text[copied..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(paths: &[&str]) -> BTreeMap<String, String> {
        paths.iter().map(|p| ((*p).into(), "b".into())).collect()
    }

    fn set(paths: &[&str]) -> BTreeSet<String> {
        paths.iter().map(|p| (*p).into()).collect()
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(a, b)| ((*a).into(), (*b).into()))
            .collect()
    }

    #[test]
    fn bug173_later_ones_move_along_and_keep_their_order() {
        let main = tree(&["migrations/0040_a.sql", "migrations/0042_b.sql"]);
        let added = [
            "migrations/0039_early.sql",
            "migrations/0040_c.down.sql",
            "migrations/0040_c.up.sql",
            "migrations/0041_d.sql",
        ];
        let mut head = main.clone();
        head.extend(tree(&added));
        assert_eq!(
            plan(&set(&added), &main, &head),
            pairs(&[
                ("migrations/0040_c.down.sql", "migrations/0043_c.down.sql"),
                ("migrations/0040_c.up.sql", "migrations/0043_c.up.sql"),
                ("migrations/0041_d.sql", "migrations/0044_d.sql"),
            ])
        );
    }

    #[test]
    fn bug173_a_free_number_or_another_folder_is_left_alone() {
        let main = tree(&["a/migrations/0001_x.sql", "a/migrations/0003_y.sql"]);
        let added = ["a/migrations/0002_z.sql", "b/migrations/0001_x.sql"];
        let mut head = main.clone();
        head.extend(tree(&added));
        assert!(plan(&set(&added), &main, &head).is_empty());
        // The pull request moved main's file away: its number is free in this head.
        let head = tree(&["migrations/0001_new.sql"]);
        let main = tree(&["migrations/0001_old.sql"]);
        let added = set(&["migrations/0001_new.sql"]);
        assert!(plan(&added, &main, &head).is_empty());
    }

    #[test]
    fn bug173_the_name_without_numbers_keeps_the_order() {
        let a = unnumbered(&set(&["migrations/0040_x.sql", "migrations/0041_y.sql"]));
        let b = unnumbered(&set(&["migrations/0050_x.sql", "migrations/0051_y.sql"]));
        let swapped = unnumbered(&set(&["migrations/0051_x.sql", "migrations/0050_y.sql"]));
        assert!(a.values().eq(b.values()));
        assert!(!a.values().eq(swapped.values()));
    }

    #[test]
    fn bug173_references_to_the_old_name_are_rewritten_once() {
        let renames = pairs(&[
            ("m/0040_x.sql", "m/0041_x.sql"),
            ("m/0041_x.sql", "m/0042_x.sql"),
        ]);
        assert_eq!(
            rewrite("é ../m/0040_x.sql, `0041_x.sql`", &renames).as_deref(),
            Some("é ../m/0041_x.sql, `0042_x.sql`")
        );
        assert_eq!(rewrite("10040_x.sql and 0040_x", &renames), None);
    }
}
