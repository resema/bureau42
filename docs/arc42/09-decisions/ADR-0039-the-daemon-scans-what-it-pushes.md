# ADR-0039: The daemon scans what it is about to push

- Status: rejected: F184 dropped by the owner, 2026-12-30; its requirements are
  deprecated
- Requirements: StR-32, StR-33; SYS-103, SYS-104, SYS-106; SYS-61
- ASSUMPTION: everything below; the owner asked only for the scan, the stop
  and the report (issue #184)

## Context

Every result of a step reaches GitHub through `CodeHost::push_branch`, from a
repository the daemon made itself (SYS-61). The scan must see exactly what
goes out, must know the login the run got, and must not be something the
agent can configure or skip. The agent's clone is shallow, and it can write
every ref in it, so the clone cannot say what the remote already has.

## Decision

1. **The scan is part of the push.** `push_branch` fills the daemon's own
   repository with all branches of the remote and then the clone's `HEAD`,
   scans, and pushes the very commit it scanned. A caller cannot push without
   it: the port takes the run's logins as an argument.
2. **The scanner is our own**, the crate `b42-scan`: the run's login as it is
   and in base64, hex and URL encoding, then fixed patterns for known kinds
   of tokens and private keys. No file of the repository changes what it
   looks for.
3. **It reads what is new**: each commit that no branch of the remote holds,
   as the raw commit object, the branch name, the paths it adds, and the lines
   it adds compared with every parent. Diffs are forced to text, without
   rename detection, external diff or textconv.
4. **It fails closed.** A git error, a time limit or a size limit stops the
   push like a finding does.
5. **There is no override.** A stopped push is a typed error that each lane
   turns into an exception of its own work item, with `retry` and `drop`.

## Alternatives

- **gitleaks or trufflehog**: more patterns, but a further binary to install
  and pin on the host, repository files that can switch findings off, and the
  run's own login and its encodings still need our code.
- **A git hook or GitHub's push protection**: a hook is what SYS-61 keeps
  off; push protection does not know the run's login and reports to GitHub,
  not to the Inbox.
- **Scan in the runner after the run**: what is scanned and what is pushed
  could differ, and a new caller of the push would not be covered.

## Consequences

- A secret that is split, encrypted, compressed or encoded otherwise passes,
  as does a token of a kind without a pattern.
- A made-up key of a known form in a test stops the push.
- Every push first fetches the remote's branches, which costs time and
  network in proportion to the repository.
- `retry` runs the whole step again, also when only the fetch failed.
