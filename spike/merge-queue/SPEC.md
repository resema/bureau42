# Merge queue — specification

`mq` merges branches into `main` of a git repository one at a time: each
branch is merged onto the current `main` in a scratch clone, a check command
runs on the result, and only a green result is pushed. Its state lives in
Postgres. It is the merge queue of bureau42 next.

## General

- The database URL is in `MQ_DATABASE_URL`.
- Built with `make build` to `./bin/mq`. `make test` runs your own tests.
- Use the `git` command line for all git work (no git library).
- Exit codes: `0` ok, `2` invalid input, `3` not allowed in the current state,
  `4` not found, `5` busy, `1` any other error. Error messages go to stderr.
- A repository's origin is a local **bare** git repository with a branch `main`.

## Commands

### MQ-1 `mq migrate`
Creates the schema. Running it again changes nothing and exits 0.

### MQ-2 `mq repo add <name> --origin <path> --check <cmd> [--regenerate <file>=<cmd>]...`
- Registers a repository. `<path>` must be a bare git repository with a branch
  `main`; otherwise exit 2. A name that exists already: exit 3.
- `--check`: a shell command (run with `sh -c`) that decides whether a merge
  result is green (exit 0) or red (anything else).
- `--regenerate <file>=<cmd>`: `<file>` is a path in the repository that is
  generated; `<cmd>` (run with `sh -c`) regenerates it. May be given several times.
- Prints nothing.

### MQ-3 `mq enqueue <repo> <branch> [--priority high|normal]`
- Default priority `normal`; any other value: exit 2.
- Unknown repo, or `<branch>` does not exist in the origin: exit 4.
- The same branch already `queued` or `testing` in that repo: exit 3.
- Prints the new entry's id (a positive integer) and a newline, nothing else.

### MQ-4 `mq status <repo> [--json]`
- Unknown repo: exit 4.
- Text: one line per entry, ordered by id: `#<id> <state> <branch>`.
- `--json`: an array of objects, ordered by id, with the keys `id` (number),
  `branch`, `priority` (`high` or `normal`), `state`, `merged_sha` (string or
  `null`), `detail` (string, `""` when there is none) and `conflicts` (array of
  paths, sorted, `[]` when there are none).
- States: `queued`, `testing`, `merged`, `failed`, `conflict`, `cancelled`.

### MQ-5 `mq cancel <id>`
A `queued` entry becomes `cancelled`. Any other state: exit 3. Unknown id: exit 4.

### MQ-6 `mq run <repo> --once`
Processes queued entries until none is left, then exits 0 (also when entries
failed). Unknown repo: exit 4. Order: priority `high` before `normal`, then by
id. Entries enqueued while the run is going are processed in the same run.

For each entry:

1. Its state becomes `testing`.
2. In a fresh scratch clone of the origin at the current `main`, merge the
   branch: `git merge --no-ff -m "Merge <branch> (mq #<id>)" origin/<branch>`.
3. **Conflicts.** If every conflicted path is a `--regenerate` file: for each,
   take `main`'s version, run its command in the clone's root, stage the file,
   and commit the merge with the same message. Otherwise the state becomes
   `conflict`, `conflicts` lists the conflicted paths, and `main` is unchanged.
4. **Check.** Run the check command with `sh -c` in the clone's root.
   Not 0: state `failed`, `detail` holds the last 20 lines (at most) of its
   combined output; `main` is unchanged.
5. **Green:** push the merge commit to the origin's `main` (a fast-forward);
   `merged_sha` is that commit's sha; state `merged`.

Each entry is tested on `main` as it is after the entries merged before it.

### MQ-7 One run per repository
Only one `mq run` works on a repository at a time, across processes. A second
`mq run` on the same repository exits 5 at once and changes nothing. Runs on
different repositories do not block each other.

### MQ-8 Recovery after a crash
A run can be killed at any moment (also `kill -9`). The next run on that
repository first repairs:

- An entry left in `testing` whose merge commit — a commit on the origin's
  `main` whose message ends with `(mq #<id>)` — is already on `main` becomes
  `merged` with that commit's sha. It is not tested or merged again.
- Every other entry left in `testing` becomes `queued` again and is processed
  normally.

No entry is ever merged twice.
