# Handoff: Cut #230

## State

- `docs/features/230/stories.toml` holds 11 stories that build SYS-160 to
  SYS-169. Numbers, ids, order and paths are unchanged.
- Changed for the owner's note: story `run-mode` now writes into ADR-0069 what
  limits a CLI without permission prompts, and tests the container limits.
- ADR-0009 and ADR-0069 are NOT changed yet. Cut may change only the plan and
  this handoff, so both amendments are the first part of `run-mode`.
- The Check step was NOT run. This step is Cut and cannot start it. No review
  of mine replaces it.
- Nothing was run or tested. What follows is from reading the code.

What limits a CLI without permission prompts, in this clone:

- Limits: 4 CPUs, 6 GB and 2048 processes per container; mounts for work, home
  and context (read only); no GitHub login inside; the wall timeout (20 min by
  default), enforced by the host. Source: `crates/b42-runner/src/runtime.rs`,
  `runner.rs`, `crates/b42-wire/src/agent.rs`.
- No network limit. `run_args` sets no network, so the container can connect
  anywhere and it holds the vendor's login. A tricked or faulty CLI could send
  that login and the repository to any host.
- ADR-0069 says: "Its container and the limits on it (ADR-0038, ADR-0039) are
  the boundary." Both ADRs are `proposed` and I found neither built.
- Even when built, ADR-0038 says: "A limit on hosts is not a limit on data".
- The step budget counts what the CLI itself reports, so it does not bound a
  CLI that reports wrongly.
- This is not new with #230: headless Claude runs use
  `--dangerously-skip-permissions` and Codex runs
  `--dangerously-bypass-approvals-and-sandbox` today. New is that any further
  CLI gets the same.

What happened with the token budget:

- `crates/b42-runner/src/spec.rs` gives the Check step its own budget,
  `CHECK_BUDGET_TOKENS`, of 2,000,000. 2,084,689 tokens is over it.
- The message is wrong, not the count: `crates/b42-wire/src/agent.rs` (line 334)
  prints the general budget, `self.budget_tokens` (5,000,000), and not the
  budget of the run, `spec.budget_tokens`.
- `B42_STEP_BUDGET_TOKENS` cannot raise the Check budget: the runner takes the
  smaller of the two.

## Assumptions

- ASSUMPTION: the item that showed the budget message is about a Check run. I
  cannot see live state.
- ASSUMPTION: #184 is not on the default branch. The clone has no proxy and no
  push scan.
- ASSUMPTION: #229 and F190 are merged before the stories are built. If #229
  did not add `step_runs.agent`, `run-mode` adds it. If F190 is missing,
  `limits` is much larger than it reads and should be cut again.
- ASSUMPTION: the sentence in the owner's note after "the owner's words of
  2026-12-28" is the wording to quote.
- ASSUMPTION: the first line is `<A> has no live chat yet: this view is read
  only.` It shows for every followed run of an adapter without interactive
  mode, also when no live chat was asked for.
- ASSUMPTION: Codex gets no live chat in this feature. It uses the fallback.
  The spike's result is not in the clone.
- ASSUMPTION: the deciding run stays headless (ADR-0036).
- ASSUMPTION: the default of `B42_RUN_MODE` stays `headless`; the owner's host
  sets `interactive`.
- ASSUMPTION: the end-to-end test types into the script's standard input in
  place of `docker attach`. The attach in a real pane and image is shown by
  hand.
- ASSUMPTION: if #184 is built before `seam`, wiring the adapter's hosts and
  login forms needs only `crates/b42-runner/src/egress.rs` besides the seam's
  other paths. If #184 is not built, `seam` only declares both methods.
- ASSUMPTION: no run pane title names Claude in the code, so no story changes
  pane titles for SYS-162.
- ASSUMPTION: `Cargo.lock` and the adapter's dependency line count as part of
  "one registry arm".
- ASSUMPTION: the agent's name in texts is its id with the first letter in
  upper case.
- ASSUMPTION: unit tests inside `src` files are not protected tests, so Build
  may change them.
- ASSUMPTION: `limits` can keep the signatures existing tests call, so it names
  no changed test.
- ASSUMPTION: the golden tests of Claude can map the old home to the new one
  in code, so that no fixture file is edited.
- ASSUMPTION: the Accept step writes `f230.rs` from the amended `feature.md`.
- ASSUMPTION: `b42-acceptance` enabling the feature `fake` turns it on for the
  whole workspace test build, so the `b42` under test knows `fake`.

## Owner answers

The owner's note on this rerun: "Owner: run the Check step on this design
before it comes back; it did not run (the item says the token budget of 5000000
was used up at 2084689 tokens, which does not add up - say what happened). Look
again at ADR-0069's fallback 'allows every tool in the container; no item' for
a CLI without permission prompts: that is a security decision; state what
limits it."

The owner's earlier note: "Amend ADR-0009 with the owner's words of
2026-12-28: the run pane is the live agent chat in the container, typed into
directly, for every agent; no vendor lock-in. SYS-164 stays only as a
fallback: the pane's first line says the CLI has no live chat yet and the view
is read only. The guide makes interactive mode the goal for every CLI. The fake
CLI gets an interactive mode that echoes typed text, so the acceptance proves
the live chat path. Take the UI section of issue #230 into account."

The issue's words, owner, 2026-12-28: "I also want to be able to extend with a
third or forth cli like codex, claude. There shall be an easy way to expand
b42." And: "I also do not want a vendor lock in!" Proof with a fake CLI (owner,
2026-12-28).

## Next

- QUESTION: A CLI without permission prompts may use every tool, and today its
  container has open network and holds the vendor's login. Accept that until
  #184 is built (as the plan does), or must #184 be built first? Refusing such
  CLIs without it would also stop Codex.
- QUESTION: Should each adapter's source be a protected path (`ask` in
  `bureau42.toml`)? An adapter names the hosts its runs may reach (SYS-169),
  and today only two files of the Claude adapter are listed.
- QUESTION: The Check step stopped at its own budget of 2,000,000 tokens, just
  under what it used (2,084,689). Raise it? It needs a code change outside
  #230, and without it Check may fail again on this design.
- QUESTION: What does the UI section of issue #230 say? It did not reach this
  step. Please paste it into a note and rerun Cut, or confirm the plan as is.
- QUESTION: Your words say "for every agent", but this plan builds no live chat
  for Codex; its pane says it is read only. Is that enough for #230, with
  Codex's live chat as its own feature?
- QUESTION: Without `B42_RUN_MODE=interactive` runs are headless, so no pane
  is a chat. Should interactive become the default? The plan does not change
  it.
- The Check step still has to run on this design before you approve it. It is
  the daemon's to start.
- File a bug for the wrong budget number in the message
  (`crates/b42-wire/src/agent.rs`, line 334). No story here fixes it.
- ADR-0069 still reads as the design left it. If you want its security wording
  fixed before approving the design, send it back to Design.
- These questions did not pass the `author`, `reviewer` and `checker` agents of
  `AGENTS.md`: this step cannot start them.
- Check that #229 and F190 are on the default branch before the first story.
- Protected paths will ask the owner: `images/**`, `**/Cargo.toml`,
  `Cargo.lock`, migrations, `runtime.rs`, `b42-wire/src/agent.rs`, and
  Claude's `launch.rs` and `permission.rs`.
- The owner rebuilds both agent images when `agent-user` is deployed. The
  daemon and the images must change the home together, so do not deploy
  between them.
- The guide is not in the paths of `fake-cli`. A gap found there is a fix to
  `guide`, so that the fake's commit stays within the guide's places.
- #184 will add a field to `ContainerSpec` (arc42 5). The two tests that build
  it field by field will then need an edit that a Test step cannot compile.
