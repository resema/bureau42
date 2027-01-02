//! F179 story `rules`: what the fixed rules leave with the owner (SYS-93, SYS-94). No database.

use b42_auto::rules::{
    Case, Change, ChangedFile, Changes, Rule, adr_or_str_files, data_loss_files, holds,
    protected_files,
};
use std::collections::BTreeSet;

const MIGRATION: &str = "crates/b42-store/migrations/0099_next.sql";

fn file(path: &str, change: Change) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        previous: None,
        change,
        content: Some("text\n".to_owned()),
    }
}

fn modified(path: &str) -> ChangedFile {
    file(path, Change::Modified)
}

fn renamed(from: &str, to: &str) -> ChangedFile {
    ChangedFile {
        previous: Some(from.to_owned()),
        ..file(to, Change::Renamed)
    }
}

fn migration(sql: &str) -> ChangedFile {
    ChangedFile {
        content: Some(sql.to_owned()),
        ..file(MIGRATION, Change::Added)
    }
}

fn list(files: &[ChangedFile]) -> Changes {
    Changes {
        files: files.to_vec(),
        complete: true,
    }
}

/// The rules that hold an item of bureau42's own repository with these changed files.
fn own(case: Case, files: &[ChangedFile]) -> BTreeSet<Rule> {
    holds(&case, true, Some(&list(files)))
}

fn set(rules: &[Rule]) -> BTreeSet<Rule> {
    rules.iter().copied().collect()
}

fn question(file: &str) -> Case {
    Case::Question {
        file: file.to_owned(),
    }
}

// ADRs and stakeholder requirements.

#[test]
fn f179_an_intent_cut_or_protected_path_that_touches_an_adr_or_str_waits() {
    let adr = "docs/arc42/09-decisions/ADR-0099-new.md";
    let str_file = "docs/requirements/stakeholder.md";
    let changes = [
        file(adr, Change::Added),
        modified(adr),
        file(adr, Change::Removed),
        renamed(adr, "docs/old/ADR-0099-new.md"),
        renamed("docs/old/ADR-0099-new.md", adr),
        file(str_file, Change::Added),
        modified(str_file),
        file(str_file, Change::Removed),
        renamed(str_file, "docs/requirements/old.md"),
    ];
    for case in [Case::Intent, Case::Cut, Case::ProtectedPath] {
        for change in &changes {
            let files = [modified("docs/features/9/feature.md"), change.clone()];
            assert_eq!(
                own(case.clone(), &files),
                set(&[Rule::AdrOrStr]),
                "{case:?} {change:?}"
            );
        }
    }
    // Also outside bureau42's own repository.
    for case in [Case::Intent, Case::Cut] {
        let changes = list(&[modified(str_file)]);
        assert_eq!(
            holds(&case, false, Some(&changes)),
            set(&[Rule::AdrOrStr]),
            "{case:?}"
        );
    }
}

#[test]
fn f179_an_intent_or_cut_without_an_adr_or_str_is_not_held() {
    let files = [
        file("docs/features/9/feature.md", Change::Added),
        modified("docs/features/9/stories.toml"),
        modified("docs/requirements/system.md"),
        modified("docs/arc42/08-crosscutting-concepts.md"),
    ];
    for case in [Case::Intent, Case::Cut] {
        for own_repository in [true, false] {
            assert_eq!(
                holds(&case, own_repository, Some(&list(&files))),
                set(&[]),
                "{case:?} own {own_repository}"
            );
        }
    }
}

#[test]
fn f179_an_open_question_in_an_adr_or_the_stakeholder_requirements_waits() {
    for file in [
        "docs/arc42/09-decisions/ADR-0035-auto-mode.md",
        "docs/requirements/stakeholder.md",
        "Docs/Requirements/Stakeholder.MD",
    ] {
        assert_eq!(own(question(file), &[]), set(&[Rule::AdrOrStr]), "{file}");
    }
    for file in [
        "docs/features/179/feature.md",
        "docs/requirements/system.md",
        "docs/arc42/08-crosscutting-concepts.md",
    ] {
        assert_eq!(own(question(file), &[]), set(&[]), "{file}");
    }
}

// Data loss: the file list.

#[test]
fn f179_a_deploy_or_merge_of_code_that_holds_the_data_waits() {
    let paths = [
        "crates/b42/src/deploy.rs",
        "crates/b42/src/deploy_rehearsal.rs",
        "crates/b42/src/release.rs",
        "crates/b42/src/supervise.rs",
        "crates/b42/src/target.rs",
        "crates/b42/src/rehearsal.rs",
        "crates/b42/src/install.rs",
        "crates/b42-wire/src/deploy.rs",
        "crates/b42-store/src/lib.rs",
        "crates/b42-store/src/deeper/query.rs",
        "crates/b42d/src/main.rs",
        "crates/b42/src/main.rs",
        "compose.yaml",
    ];
    for path in paths {
        for change in [
            modified(path),
            file(path, Change::Added),
            file(path, Change::Removed),
            renamed(path, "crates/b42-board/src/moved.rs"),
        ] {
            assert_eq!(
                own(Case::Deploy, std::slice::from_ref(&change)),
                set(&[Rule::DataLoss]),
                "deploy {change:?}"
            );
            assert!(
                own(Case::ProtectedPath, std::slice::from_ref(&change)).contains(&Rule::DataLoss),
                "protected path {change:?}"
            );
        }
    }
}

#[test]
fn f179_a_deploy_of_code_that_only_uses_the_data_is_not_held() {
    let files = [
        modified("crates/b42/src/lib.rs"),
        modified("crates/b42d/src/feed.rs"),
        modified("crates/b42-wire/src/queue.rs"),
        modified("crates/b42-board/src/db.rs"),
        modified("crates/b42-store/tests/schema.rs"),
        modified("crates/b42-queue/src/migrations.rs"),
        // A deploy answer changes no ADR or StR.
        modified("docs/requirements/stakeholder.md"),
        file("docs/arc42/09-decisions/ADR-0099-new.md", Change::Added),
    ];
    assert_eq!(own(Case::Deploy, &files), set(&[]));
}

// Data loss: migrations.

#[test]
fn f179_a_new_migration_that_only_creates_or_adds_goes_out() {
    let safe = [
        "create table notes (id bigint primary key, body text not null);\n",
        "CREATE TABLE IF NOT EXISTS notes (\n    id int,\n    at timestamptz default now()\n);\n",
        "create index notes_at on notes (at);\n",
        "create unique index if not exists notes_id on notes (id);\n",
        "alter table notes add column tag text;\n",
        "ALTER TABLE notes ADD COLUMN tag text NOT NULL DEFAULT 'none';\n",
        "alter table notes add column n int default 0 not null;\n",
        "alter table notes add column a int, add column b text default 'x';\n",
        "-- drop table notes; is only said here\nalter table notes add column tag text;\n",
        "/* truncate notes;\n   delete from notes; */\ncreate table t (id int);\n",
        "create table a (id int);\n\ncreate index a_id on a (id);\nalter table b add column c int;\n",
    ];
    for sql in safe {
        assert_eq!(own(Case::Deploy, &[migration(sql)]), set(&[]), "{sql}");
        // The merge still touches a migration, which SYS-94 protects.
        assert_eq!(
            own(Case::ProtectedPath, &[migration(sql)]),
            set(&[Rule::ProtectedFile]),
            "{sql}"
        );
    }
}

#[test]
fn f179_a_new_migration_that_does_more_waits() {
    let risky = [
        "drop table notes;",
        "alter table notes drop column tag;",
        "delete from notes;",
        "truncate notes;",
        "update notes set tag = 'x';",
        "insert into notes (id) values (1);",
        "alter table notes rename to memos;",
        "alter table notes rename column tag to label;",
        "alter table notes alter column tag type int using tag::int;",
        "alter table notes drop constraint notes_pkey;",
        "alter table notes add constraint notes_n check (n > 0);",
        "alter table notes add column tag text not null;",
        "alter table notes add column key int primary key;",
        "alter table notes add column a int, drop column b;",
        "alter table notes add column a int, add column b int not null;",
        "drop index notes_at;",
        "create or replace function f() returns int language sql as 'select 1';",
        "do $$ begin delete from notes; end $$;",
        "create table t (id int);\ndrop table notes;",
        "create table t (id int); -- harmless\nDELETE FROM notes;",
        "/* note */ DROP TABLE notes;",
    ];
    for sql in risky {
        assert_eq!(
            own(Case::Deploy, &[migration(sql)]),
            set(&[Rule::DataLoss]),
            "{sql}"
        );
        assert_eq!(
            own(Case::ProtectedPath, &[migration(sql)]),
            set(&[Rule::DataLoss, Rule::ProtectedFile]),
            "{sql}"
        );
    }
}

#[test]
fn f179_a_change_to_an_existing_migration_waits() {
    let harmless = "create table t (id int);\n";
    let existing = |change| ChangedFile {
        content: Some(harmless.to_owned()),
        ..file(MIGRATION, change)
    };
    for change in [
        existing(Change::Modified),
        existing(Change::Removed),
        ChangedFile {
            previous: Some("crates/b42-store/migrations/0001_initial.sql".to_owned()),
            ..existing(Change::Renamed)
        },
    ] {
        assert_eq!(
            own(Case::Deploy, std::slice::from_ref(&change)),
            set(&[Rule::DataLoss]),
            "{change:?}"
        );
    }
}

#[test]
fn f179_a_new_migration_that_was_not_read_waits() {
    let unread = ChangedFile {
        content: None,
        ..file(MIGRATION, Change::Added)
    };
    assert_eq!(own(Case::Deploy, &[unread]), set(&[Rule::DataLoss]));
}

// Protected files of SYS-94.

#[test]
fn f179_a_protected_path_merge_of_a_file_of_sys94_waits() {
    let paths = [
        "bureau42.toml",
        ".github/workflows/ci.yml",
        "AGENTS.md",
        "docs/AGENTS.md",
        "CLAUDE.md",
        "crates/b42/CLAUDE.md",
        ".claude/settings.json",
        "crates/b42/.claude/agents/a.md",
        "playbooks/fix.md",
        "images/agent-rust/Dockerfile",
        "compose.yaml",
        "scripts/mergechain.sh",
        ".config/nextest.toml",
        ".cargo/config.toml",
        "rust-toolchain.toml",
        "Cargo.toml",
        "crates/b42/Cargo.toml",
        "Cargo.lock",
        "build.rs",
        "crates/b42/build.rs",
        "crates/b42-testdb/src/lib.rs",
        MIGRATION,
    ];
    for path in paths {
        for change in [
            modified(path),
            file(path, Change::Removed),
            renamed(path, "docs/moved.md"),
        ] {
            assert!(
                own(Case::ProtectedPath, std::slice::from_ref(&change))
                    .contains(&Rule::ProtectedFile),
                "{change:?}"
            );
        }
    }
}

#[test]
fn f179_a_protected_path_merge_of_other_files_in_the_own_repository_is_not_held() {
    // Owner, 2026-12-30 (Inbox 420, 431): every glob of `ask` waits for the owner, so a change
    // of the merge queue, auto mode's own rules or run isolation is held; only files outside
    // `ask` are answered.
    for path in [
        "crates/b42-queue/src/engine.rs",
        "crates/b42-auto/src/rules.rs",
        "crates/b42-runner/src/trusted.rs",
        "crates/b42-agent-claude/src/launch.rs",
    ] {
        assert!(
            own(Case::ProtectedPath, &[modified(path)]).contains(&Rule::ProtectedFile),
            "{path}"
        );
    }
    let files = [
        modified("crates/b42-board/src/plan.rs"),
        file("crates/b42-board/tests/bug.rs", Change::Added),
        modified("README.md"),
    ];
    assert_eq!(own(Case::ProtectedPath, &files), set(&[]));
}

/// Bug #480 (owner, 2027-01-02): every adapter's launch and permission files are protected, not
/// only those of one adapter. `new` stands for an adapter that is not there yet.
#[test]
fn f179_the_launch_and_permission_files_of_every_adapter_are_protected() {
    let mut unprotected = Vec::new();
    for adapter in ["claude", "codex", "kimi", "new"] {
        for file in ["launch.rs", "permission.rs"] {
            let path = format!("crates/b42-agent-{adapter}/src/{file}");
            if !own(Case::ProtectedPath, &[modified(&path)]).contains(&Rule::ProtectedFile) {
                unprotected.push(path);
            }
        }
    }
    assert_eq!(unprotected, Vec::<String>::new());
}

#[test]
fn f179_a_protected_path_merge_in_another_repository_waits() {
    let changes = list(&[modified("crates/b42-queue/src/engine.rs")]);
    assert_eq!(
        holds(&Case::ProtectedPath, false, Some(&changes)),
        set(&[Rule::OtherRepository])
    );
}

// Matching and lists that cannot be trusted.

#[test]
fn f179_paths_match_without_regard_to_case() {
    for path in [
        "Docs/Arc42/09-Decisions/ADR-0099-new.md",
        "DOCS/REQUIREMENTS/Stakeholder.MD",
    ] {
        assert_eq!(
            own(Case::Intent, &[modified(path)]),
            set(&[Rule::AdrOrStr]),
            "{path}"
        );
    }
    for path in [
        "Crates/B42-Store/SRC/lib.rs",
        "Compose.YAML",
        "crates/b42-store/Migrations/0001_initial.SQL",
    ] {
        assert_eq!(
            own(Case::Deploy, &[modified(path)]),
            set(&[Rule::DataLoss]),
            "{path}"
        );
    }
    for path in [
        "BUREAU42.TOML",
        "agents.md",
        ".GitHub/workflows/ci.yml",
        "crates/b42/cargo.TOML",
        "Scripts/mergechain.sh",
    ] {
        assert_eq!(
            own(Case::ProtectedPath, &[modified(path)]),
            set(&[Rule::ProtectedFile]),
            "{path}"
        );
    }
}

#[test]
fn f179_a_cut_or_unreadable_file_list_is_a_hit() {
    let cut = Changes {
        files: vec![modified("README.md")],
        complete: false,
    };
    for changes in [Some(&cut), None] {
        for case in [Case::Intent, Case::Cut] {
            assert_eq!(
                holds(&case, true, changes),
                set(&[Rule::AdrOrStr]),
                "{case:?} {changes:?}"
            );
        }
        assert_eq!(
            holds(&Case::Deploy, true, changes),
            set(&[Rule::DataLoss]),
            "{changes:?}"
        );
        assert_eq!(
            holds(&Case::ProtectedPath, true, changes),
            set(&[Rule::AdrOrStr, Rule::DataLoss, Rule::ProtectedFile]),
            "{changes:?}"
        );
    }
}

#[test]
fn f179_a_retry_or_a_permission_is_held_by_no_file_rule() {
    let files = [
        modified("docs/requirements/stakeholder.md"),
        modified("compose.yaml"),
    ];
    for case in [Case::Retry, Case::Permission] {
        assert_eq!(own(case.clone(), &files), set(&[]), "{case:?}");
    }
}

// The lists and bureau42.toml's `ask` (arc42 08).

/// In `ask` and not in the rules: none. Owner, 2026-12-30 (Inbox 420): auto mode approves no
/// change to a file of `ask`.
const ONLY_IN_ASK: &[&str] = &[];

/// Waits in auto mode, though not every change of it asks the owner otherwise.
const ONLY_IN_RULES: &[&str] = &[
    "crates/b42/src/install.rs",
    "crates/b42/src/rehearsal.rs",
    "crates/b42/src/target.rs",
    "crates/b42-store/src/**",
    "crates/b42/src/main.rs",
    "crates/b42d/src/main.rs",
];

#[test]
fn f179_the_rule_lists_differ_from_ask_only_as_intended() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bureau42.toml");
    let policy: toml::Table = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let ask: BTreeSet<&str> = policy["ask"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let rules: BTreeSet<&str> = protected_files()
        .iter()
        .chain(data_loss_files())
        .chain(adr_or_str_files())
        .copied()
        .collect();

    let only_in_ask: Vec<&str> = ask.difference(&rules).copied().collect();
    let only_in_rules: Vec<&str> = rules.difference(&ask).copied().collect();

    let unlisted = |found: &[&str], intended: &[&str]| -> Vec<String> {
        let found: BTreeSet<&str> = found.iter().copied().collect();
        let intended: BTreeSet<&str> = intended.iter().copied().collect();
        found
            .symmetric_difference(&intended)
            .map(|p| (*p).to_owned())
            .collect()
    };
    assert_eq!(
        unlisted(&only_in_ask, ONLY_IN_ASK),
        Vec::<String>::new(),
        "in bureau42.toml's `ask` and not in rules.rs, against what is listed as intended"
    );
    assert_eq!(
        unlisted(&only_in_rules, ONLY_IN_RULES),
        Vec::<String>::new(),
        "in rules.rs and not in bureau42.toml's `ask`, against what is listed as intended"
    );
}
