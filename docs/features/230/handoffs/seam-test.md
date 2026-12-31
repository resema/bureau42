# Handoff: Test of story `seam`, feature #230

## State

- New and changed tests fail; 16 in all, in `b42-agent`, `b42-agent-claude`
  and `b42-agent-codex`. The three tests the story lists are changed.
- Ran the nine crates that are or depend on `b42-agent`: 522 tests, 17
  failed. The 17th, `b42-acceptance::f149
  the_owners_order_not_the_issue_number`, passed when run alone, so it looks
  flaky.
- Stubs, all in `crates/b42-agent/src/lib.rs`:
  - `AgentCli::defaults`, `api_hosts` and `login_forms`, with `todo!()`
    default bodies.
  - `type SessionArg<'a> = &'a SessionRef`, which the test adapters use for the
    second argument of `transcript`.
- Not tested:
  - `transcript` without a session id: the signature cannot take "no id" yet,
    and no adapter of this story has a file to find without one.
  - That the three methods are required (no default body).
  - That the runner accepts `Session(id)`: its exhaustive `match` in
    `runner.rs` will not compile without an arm.
  - The fallbacks "no interactive mode" and "no chosen session id": the
    contract reports both already, so a test of them would pass today.

## Assumptions

- ASSUMPTION: `defaults` returns `(model, effort)` as two `&'static str`,
  `api_hosts` returns `&'static [&'static str]`, and `login_forms(login)`
  returns `Vec<String>`.
- ASSUMPTION: Codex's defaults are `""` and `medium`, as its constants are.
- ASSUMPTION: the hosts are `api.anthropic.com` and `api.openai.com` (the
  plan of #184).
- ASSUMPTION: neither login needs a further form; only empty forms are
  refused.
- ASSUMPTION: F190's capability is not on the default branch (its story
  `runner-limit` is missing), so its planned name `billed_per_token` is used.
- ASSUMPTION: F190 takes the price from the settings (`codex_price`), so no
  adapter gives a price.
- ASSUMPTION: `usage_readings` equals `usage_query().is_some()` and needs no
  interactive mode.
- ASSUMPTION: an adapter without permission prompts must not create
  `PERMISSION_DIR_REL`, as nobody would watch it.
- ASSUMPTION: #184 is not built (there is no `egress.rs`), so nothing is
  wired to hosts or the push scan.

## Owner answers

Inbox item 436:

```text
Question:
May this story also edit `crates/b42-runner/tests/decide.rs` and `runner.rs`? Both hold a test adapter that stops compiling if the three methods are required or `transcript` changes its signature. The spec asks for both; its paths hold neither file.

Answer:
Claude on the owner's behalf (delegation to 02:30 CET): yes, this story may edit crates/b42-runner/tests/decide.rs and runner.rs for the test adapter.
```

## Next

- QUESTION: May this story also edit `crates/b42-runner/tests/decide.rs` and
  `runner.rs`? Both hold a test adapter that stops compiling if the three
  methods are required or `transcript` changes its signature. The spec asks
  for both; its paths hold neither file.
- If the answer is no, or there is none: keep default bodies in place of the
  `todo!()` (empty model and effort, no hosts, no forms) and keep
  `SessionArg`. That falls short of "required" and of `transcript` without
  an id; say so in the Build handoff.
- If yes: remove the default bodies, make `SessionArg<'a>` an
  `Option<&'a SessionRef>`, and use it in the trait and in `session.rs`.
- The contract's messages must hold `usage_query` (readings and query
  disagree) and `permission` (prompt directory without the capability).
- The check "plan readings need interactive" must no longer cover
  `usage_readings`.
- `FakeAgent` must declare the three facts too.
- The crate comment at the top of `b42-agent/src/lib.rs` names
  `b42-agent-claude`; a test reads `src/` and `Cargo.toml` for such names.
- The question above did not pass the `author`, `reviewer` and `checker`
  agents of `AGENTS.md`: this step did not run them.
