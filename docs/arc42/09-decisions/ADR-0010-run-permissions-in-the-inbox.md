# ADR-0010: Run permissions in the inbox

- Status: accepted (owner, 2026-12-24); amends
  [ADR-0009](ADR-0009-run-panes-are-interactive.md)
- Requirements: [SYS-26](../../requirements/system.md) (the inbox is what needs
  the owner), [SYS-29](../../requirements/system.md#sys-29-runs-tab)

## Context

The first real interactive run (run 33, Shape, 2026-12-24) stopped at a
Claude permission dialog for `cat /context/*.md; cd /work; ls; …`. Reading
`/context` is outside the working dir, and `cd` was not allowed. Nobody saw
it: the runner only tails the session JSONL, which shows nothing while a dialog
waits, and herdr reported the pane's `agent_status` as `unknown`, because the
process in the pane is `docker attach`, not `claude`. The owner answered in
the pane by hand; the run then worked.

So ADR-0009's "herdr sees it as an agent: working, blocked or done" does not
hold for an attached container. A run that waits for the owner is invisible.

## Decision

1. **Permission prompts go to the inbox.** The interactive command loads a
   `PermissionRequest` hook (`--settings '<json>'`). The hook is a POSIX `sh`
   script the runner writes into the run's home (`.b42/permission-hook.sh`,
   `/home/claude/.b42/…` in the container). It writes Claude's request JSON to
   `.b42/permission/<n>.request.json`, waits for `<n>.answer` (`allow` or
   `deny`, then an optional message), prints Claude's decision JSON and exits.
   It removes its request file on every exit.
2. **The runner watches that directory** while the run runs. Each new request
   becomes an inbox item: kind `permission`, subject `run <id>`, title
   `<Step> <ref> asks: <tool> <command or path>`, options `allow`, `deny`, the
   full tool input in the body. Answering the item (`b42 inbox answer <id>
   allow|deny [--note …]`, or the board) writes the answer file; the deny note
   is the message Claude gets. If the request file disappears without an
   answer from the runner, the dialog was answered in the pane: the item
   closes with the note `answered in the run pane`. The running view marks
   the run `⏸ asks you`; the item counts under needs you and in herdr's
   `needs` token like any open item.
3. **Fewer prompts.** The interactive command gets `--add-dir /context` and
   the allowlist gains `Bash(cd:*)`.
4. **Lost runs.** When `b42d` starts, runs still `running` are failed with
   exit reason `lost`, and their containers are removed (`docker rm -f`).

## Consequences

- The owner can still answer in the pane. Every `allow` is the owner's own
  decision: no code answers `allow` by itself; an unreadable or unknown answer
  file is a deny.
- A waiting run no longer depends on herdr's agent detection.
- A permission item is closed with an answer that is none of its two options
  (`answered in pane`, `run ended`); the option is appended to the item so the
  table's check holds.
- Migration 0018 adds kind `permission` and recreates the kind check as the
  superset (it also lists `decision`, which another change adds in 0017).
- ASSUMPTION: `--settings` takes inline JSON next to `--setting-sources
  project`, and a `PermissionRequest` entry without `matcher` matches every
  tool.
- ASSUMPTION: Claude Code honours a hook `timeout` of 86400 s, so the dialog
  never falls through while the owner is away; the run's own timeout and
  budget still apply.
- ASSUMPTION: Claude terminates the hook with a catchable signal when the
  dialog is answered in the pane, so the hook's trap removes the request file.
  A hook killed with SIGKILL leaves its request, and the item stays open until
  the run ends.
- The `PermissionRequest` input fields used (`tool_name`, `tool_input`) and the
  output shape (`hookSpecificOutput.decision.behavior` `allow` or `deny`,
  `message`, `interrupt`) are from the Claude Code hooks documentation; the
  deny example there is assembled from its field table.
