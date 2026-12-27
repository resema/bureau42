# Handoff: fix #173

## State

- Fixed in the merge queue (`crates/b42-queue`). After updating a branch it
  compares the branch's new migrations with main. On a taken number it commits
  new names to the branch, then updates, checks and merges as usual.
- A migration on main is never renamed, and no migration's SQL is changed. If
  one new migration of a folder moves, the later new ones move too, so their
  order stays.
- Other text files the branch changes get the new file name where they named
  the old one (`src/migrations.rs`, `renumber` in `src/engine.rs`).
- The approval fingerprint holds a new migration's place in its folder, not its
  number. After its own renaming the queue also carries an existing approval
  over to the changed references.
- A lower number after a higher one needs no change: the reproduce handoff
  read in the sqlx 0.8.6 source that `Migrator::run` applies every migration
  not applied yet. No test covers this.
- Full workspace run: 1033 passed, 1 skipped, both `bug173` tests included.
  Clippy and fmt are clean. No committed test file changed.
- Renaming references and carrying the approval passed a temporary test against
  the fake, and the commit request a temporary test against a fake `gh`. Both
  were removed, so no committed test covers them. The rules for renaming have
  unit tests in `src/migrations.rs`.
- Nothing ran against real GitHub.

## Assumptions

- ASSUMPTION: migrations are `<...>/migrations/<digits>_<name>.sql`; a
  `.up.sql` and `.down.sql` pair counts as one. The next number is the highest
  in the folder plus one, at least as wide as the old one.
- ASSUMPTION: "names the file" means the full file name, such as
  `0040_usage_limit.sql`. A bare number or a name without `.sql` stays.
- ASSUMPTION: a renumbering by hand keeps the approval too, as the tests ask.
- ASSUMPTION: GitHub's `createCommitOnBranch` keeps the file mode of an edited
  file, starts CI, and words a moved head as "Expected branch to point to".
  This is from memory of GitHub's API, not checked.
- ASSUMPTION: a pull request whose file list GitHub cuts (recursive tree) may
  fail in the queue when it brings a migration.

## Owner answers

none

## Next

- `crates/b42-queue/**` is a protected path, so merging this asks the owner.
- An approval given before this change for a pull request with a new migration,
  and not yet merged, is asked once more: the fingerprint format changed.
- The first real clash is the first live test of the GitHub calls. A failure
  there fails the queue entry with "cannot renumber migrations".
- Renaming a reference in a test file changes that file on a lane branch. A CI
  proof rule that forbids test changes may then fail the checks. Not checked.
- A pull request merged by hand or by `scripts/mergechain.sh` is not checked.
