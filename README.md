# bureau42

An AI-driven software delivery line: you state the intent and approve the story
plan; agents shape, design, build and ship it, and a daemon schedules, merges
and reports.

This is the second version. The first, with its 11-desk rail, is archived
read-only in a private repository.

## Status

G0 is done: the plan, the decisions and both spikes are in
[the proposal](docs/proposals/2026-12-22-bureau42-next.md). Nothing is built
yet. G1 ("a bug fixes itself") starts with one design PR.

| Part | What |
| --- | --- |
| [Proposal](docs/proposals/2026-12-22-bureau42-next.md) | Retrospective of v1 and fliessband, the approach, the owner's decisions (Part 7), spike results (Part 8), plan G0–G5 (Part 6) |
| [spike/merge-queue](spike/merge-queue/) | The merge-queue spec and 19 black-box tests from the Rust vs Go spike; a starting point for G1's merge queue |

## Planned stack

Rust: a daemon `b42d` (Postgres state, scheduler, merge queue, herdr client)
and `b42`, a TUI shown as herdr plugin panes plus a CLI. Agents run in
containers, one per run. See Part 4.5 of the proposal.

## Develop

Needs Rust 1.100.1 (`rust-toolchain.toml`) and Docker.

```sh
# Once, for a new database: a first password, then a random one in the Keychain.
B42_DB_PASSWORD=first docker compose up -d db
B42_DATABASE_URL=postgres://postgres:first@127.0.0.1:5442/postgres \
  cargo run -p b42 -- db rotate-password
cargo run -p b42 -- migrate        # prints "migrated"
docker compose up -d test-db   # in memory, apart from the live database
export B42_TEST_DATABASE_URL=postgres://postgres:b42test@localhost:5443/postgres
cargo test
```

`.cargo/config.toml` points `B42_USAGE_CLAUDE` at no program, so that nothing
cargo runs asks the real `claude`. A daemon started with `cargo run` therefore
reads no usage and starts no run.

Run it for real, in bureau42's own herdr (the owner's herdr is not touched,
see `herdr/README.md`):

```sh
b42 up            # start the herdr instance, with the daemon in it
b42 up --attach   # the same, then open it in this terminal
b42 down          # stop it
```

### Deploy

`b42 deploy <sha|--main>` builds a commit, rehearses it, backs up the database,
switches and goes back by itself when the new build is unhealthy (ADR-0022).

The rehearsal (ADR-0058) runs after the build, while bureau42 works on. A second
instance under `$B42_HOME/rehearsal`, with its own herdr and an emptied copy of
the database in a container of its own, starts the running build, then the new
one, then the running one again, and waits for a heartbeat each time. It needs
Docker and `herdr` on the `PATH`, takes 10 minutes at most and is removed
afterwards. If a step fails or cannot run, the deploy ends as `failed`: no work
is held and the daemon keeps running. The Inbox item names the step, the reason,
the last log lines and the `b42 install` command that installs the release by
hand and skips the rehearsal. No option of `b42 deploy` skips it.

The first release is installed by hand, with the daemon stopped:

```sh
sha=$(git rev-parse HEAD)
cargo build --release
mkdir -p ~/.local/share/bureau42/releases/$sha
cp target/release/b42 target/release/b42d \
  ~/.local/share/bureau42/releases/$sha/
ln -s releases/$sha ~/.local/share/bureau42/current
~/.local/share/bureau42/current/b42 up
```

When the new build is unhealthy and the old build does not start again either,
the deploy stays in `rolling_back` and holds new work. Fix the cause and run
`b42 deploy <sha>` again to retry the rollback. When the old build runs by other
means (or you will start it later with `b42 up`), end the deploy instead:

```sh
b42 deploy --abandon
```

It lifts the hold, marks the deploy `rolled_back` and keeps the backup. It
refuses, and changes nothing, unless the deploy is rolling back, `current` is the
old release and the database has the migrations of the backup. The `b42` you run
must be new enough to know the flag: after a rollback, `current/b42` is the old
one.

A release that is built can be installed by hand, for example when a deploy
that would repair the running build is blocked (ADR-0059). `<sha>` is the full
name of its folder in `releases`:

```sh
~/.local/share/bureau42/current/b42 install <sha>
```

It holds new work, stops the daemon, backs up the database and restores that
backup once, switches and waits 2 minutes for the heartbeat. It neither
rehearses nor waits for running work: a step that runs is cut off. bureau42 is
down while the backup is made and checked. When the backup fails, the old
release starts again. When the new build does not beat, it goes back as a
deploy does and exits with 1. It refuses while a deploy runs, and first ends one
that died. If an install dies, run it again: `b42 install` and `b42 deploy` both
finish it. Given the running commit, it backs up and restarts it.

What the deploy needs can be stored in the settings file (below), so that it
does not depend on the shell. An environment variable wins over the file:

```toml
[deploy]
self_repo = "owner/bureau42"              # B42_SELF_REPO
cargo = "/Users/me/.cargo/bin/cargo"      # B42_CARGO; an absolute path
container = "bureau42-v2-db-1"            # B42_DB_CONTAINER
```

A build older than the `[deploy]` table takes a file that has it as invalid, so
do not roll back past it with the table in place. The daemon's offer to deploy a
green `main` uses the same repository; it reads it when it starts.

Settings of this host are in `~/.config/bureau42/config.toml` (or the file named
in `B42_CONFIG`). A change counts from the next pass on, without a restart:

```toml
# From how many percent of the 5 h or the 7 day plan window on new runs wait.
# Default 85. At 100 runs may end at Claude's own limit.
usage_limit_percent = 85
```

The same file says which agent runs which step. Without the table, every step
runs on Claude. The daemon reads it when it starts, so restart it after a change
(`b42 down`, `b42 up`):

```toml
[agent.steps.test]
agent = "codex"
```

You can also choose the CLI for one piece of work. It wins over this table, and
a story takes its own choice, else its feature's (ADR-0078):

```sh
b42 feature "Export as CSV" --agent codex
b42 feature release 54 --agent kimi
b42 feature agent 54.2 claude   # story 2 of feature 54; `none` clears
b42 bug agent 7 codex
```

In the Plan tab, `a` cycles the agent of the selected feature or bug. A run
whose agent is at its limit waits for it. `decide` always runs on Claude.

Codex uses its API key by default. To use your ChatGPT plan for all Codex
steps, sign in on the host with `codex login` and add this table to the same
file. Restart the daemon after changing the login or limits.

```toml
[agent.login.codex]
auth = "plan"
runs = 10
hours = 5
```

The numbers are examples. Choose positive integers for both. The board and
cost pane show starts in this rolling window, including runs in progress.
This is a local cap. It cannot measure usage outside bureau42. A reported
usage limit pauses that plan for one window from the end of the run.
Claude's plan and API spending have separate limits. To return to API
billing, replace the table contents with `auth = "api_key"`.

Plan mode requires a file login in `$CODEX_HOME/auth.json` (default
`~/.codex/auth.json`). Each run reads a fresh snapshot. The refresh token
stays on the host. If the login expires, refresh it on the host. Plan mode
never falls back to the API key. Only run trusted work with this login.
Docker administrators and code in the container can read the access token.
The container stores its sign-in file in private shared memory.

| Variable | Default | Meaning |
| --- | --- | --- |
| `B42_DATABASE_URL` | none | Postgres of the daemon, the CLI and the panes |
| `B42_DB_PORT` | `5442` | Port of the local database, without the URL |
| `B42_DB_KEYCHAIN_ITEM` | `bureau42-db-password` | Item with its password |
| `B42_DB_PASSWORD` | none | For compose only: see below |
| `B42_HOME` | `~/.local/share/bureau42` | bureau42's home; its herdr is in `herdr/` |
| `B42_SELF_REPO` | none | The registered repository that is bureau42 itself |
| `B42_DB_CONTAINER` | `bureau42-v2-db-1` | Where deploy runs `pg_dump` |
| `B42_CARGO` | `cargo` | The `cargo` that builds a release |
| `B42_RUNS_DIR` | `~/.local/share/bureau42/runs` | Where agent runs keep their files |
| `B42_STEP_BUDGET_TOKENS` | `5000000` | Token budget of one agent step |
| `B42_STEP_TIMEOUT_S` | `1200` | Limit of a step; +10 % once committed |
| `B42_USAGE_CLAUDE` | `claude` | Program asked for the plan usage (SYS-38) |
| `B42_AGENT_IMAGE` | `b42-agent:dev` | Docker image of the agent |

Without `B42_DATABASE_URL`, `b42` and `b42d` connect to `127.0.0.1:5442` as
`postgres` with the password of the Keychain item `bureau42-db-password`
(SYS-67). `b42 db rotate-password` gives the database a new one; restart the
daemon afterwards (`b42 down`, `b42 up`). `docker compose up -d db` needs
`B42_DB_PASSWORD` to be set; an existing database keeps its own password, so any
value does.

The proof that a container cannot log in with the old password needs Docker:

```sh
cargo test -p b42-store --test probe -- --ignored
```

Each test works in its own schema, so tests run in parallel; the schema is dropped
when the test ends, also when it fails. Tests refuse a live bureau42 database (the
URL of `B42_DATABASE_URL`, or bureau42 tables in `public`). Before pushing:
`cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.

`b42 demo reset --repo owner/name --yes` forces the demo repository's `main`
back to its `baseline` tag, deletes its other branches, closes its open pull
requests and `bug` issues, and clears its live state in Postgres.
`b42 demo seed <1-3> --repo owner/name --yes` then adds one seeded bug and
opens its issue. Both act on the real GitHub repository and need `gh` logged
in; `reset` also needs `B42_DATABASE_URL`.
