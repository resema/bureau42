# Handoff: Cut #230

## State

- `docs/features/230/stories.toml` holds 11 stories that build SYS-160 to
  SYS-169. Numbers, ids and order are those of the earlier plan.
- This rerun brings the plan in line with ADR-0070 (a billed CLI keeps its
  money budget):
  - `seam` declares billed per token and checks the three limit rows.
  - `limits` picks money budget, plan window or neither, keys the budget by
    agent id, and has two more paths (Codex adapter, `routing.rs`).
  - `cost-pane` keeps F190's dollars and budget figures.
  - `guide` names a billed CLI's price and budget, and now also follows
    `limits`.
  - `run-mode` writes a new ADR instead of editing ADR-0009 and ADR-0069, and
    narrows SYS-166.
- No requirement, ADR, arc42 or `feature.md` text is changed by this step.
- Nothing was run or tested. What follows is from reading code and documents.

What limits a CLI without permission prompts, in the earlier Cut's reading of
the code:

- Limits: 4 CPUs, 6 GB and 2048 processes per container; mounts for work, home
  and context (read only); no GitHub login inside; the wall timeout (20 min by
  default), enforced by the host.
- No network limit. The container can connect anywhere and it holds the
  vendor's login. A tricked or faulty CLI could send that login and the
  repository to any host.
- ADR-0069 calls ADR-0038 and ADR-0039 the boundary. Both are `proposed` and
  neither was found built.
- The step budget counts what the CLI itself reports.

## Assumptions

- ASSUMPTION: #229 and F190 are merged before the stories are built. The clone
  has neither (no billed capability, no money budget). If #229 did not add
  `step_runs.agent`, `run-mode` adds it. If F190 is missing, `seam`, `limits`
  and `cost-pane` are much larger than they read and should be cut again.
- ASSUMPTION: F190's money budget lives in files within the paths of `limits`
  and `cost-pane`. It could not be read.
- ASSUMPTION: SYS-166 is narrowed to a CLI neither billed per token nor read,
  as the design assumes. `run-mode` writes it, before `limits` and
  `cost-pane` are built.
- ASSUMPTION: "an existing ADR is not changed but replaced by a new one" also
  covers the ADR-0009 amendment the owner asked for. A new ADR amends it.
- ASSUMPTION: no owner note came with this rerun, so the earlier notes hold.
- ASSUMPTION: #184 is not on the default branch. If it is built before `seam`,
  wiring hosts and login forms needs only `egress.rs` besides the seam's other
  paths.
- ASSUMPTION: the first line is `<A> has no live chat yet: this view is read
  only.` It shows for every followed run of an adapter without interactive
  mode, also when no live chat was asked for.
- ASSUMPTION: Codex gets no live chat in this feature. It uses the fallback.
- ASSUMPTION: the deciding run stays headless (ADR-0036).
- ASSUMPTION: the default of `B42_RUN_MODE` stays `headless`; the owner's host
  sets `interactive`.
- ASSUMPTION: the end-to-end test types into the script's standard input in
  place of `docker attach`. The attach in a real pane and image is shown by
  hand.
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

No new note on this rerun. Used from the earlier ones:

"Owner: run the Check step on this design before it comes back; it did not run
(the item says the token budget of 5000000 was used up at 2084689 tokens, which
does not add up - say what happened). Look again at ADR-0069's fallback 'allows
every tool in the container; no item' for a CLI without permission prompts:
that is a security decision; state what limits it."

"Amend ADR-0009 with the owner's words of 2026-12-28: the run pane is the live
agent chat in the container, typed into directly, for every agent; no vendor
lock-in. SYS-164 stays only as a fallback: the pane's first line says the CLI
has no live chat yet and the view is read only. The guide makes interactive
mode the goal for every CLI. The fake CLI gets an interactive mode that echoes
typed text, so the acceptance proves the live chat path. Take the UI section of
issue #230 into account."

The issue's words, owner, 2026-12-28: "I also want to be able to extend with a
third or forth cli like codex, claude. There shall be an easy way to expand
b42." And: "I also do not want a vendor lock in!" Proof with a fake CLI (owner,
2026-12-28).

## Next

- QUESTION: SYS-166 as written leaves every CLI without usage readings, Codex
  too, out of the dollar and budget figures. The plan narrows it to CLIs that
  are also not billed per token, so Codex keeps its money budget. Is that
  right?
- QUESTION: A CLI without permission prompts may use every tool, and today its
  container has open network and holds the vendor's login. Accept that until
  #184 is built (as the plan does), or must #184 be built first? Refusing such
  CLIs without it would also stop Codex.
- QUESTION: Should each adapter's source be a protected path (`ask` in
  `bureau42.toml`)? An adapter names the hosts its runs may reach (SYS-169).
- QUESTION: What does the UI section of issue #230 say? It did not reach this
  step. Please paste it into a note and rerun Cut, or confirm the plan as is.
- QUESTION: Your words say "for every agent", but this plan builds no live chat
  for Codex; its pane says it is read only. Is that enough for #230, with
  Codex's live chat as its own feature?
- QUESTION: Without `B42_RUN_MODE=interactive` runs are headless, so no pane
  is a chat. Should interactive become the default? The plan does not change
  it.
- A CLI neither billed nor read has no spending bound of bureau42's but each
  run's step budget and timeout.
- These questions did not pass the `author`, `reviewer` and `checker` agents of
  `AGENTS.md`: this step cannot start them.
- File a bug for the wrong budget number in the "token budget used up" message
  (`crates/b42-wire/src/agent.rs`, line 334): it prints the general budget,
  not the run's. No story here fixes it.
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
