# Handoff: Cut #230

## State

- `docs/features/230/stories.toml` holds 11 stories that build SYS-160 to
  SYS-169. Numbers and ids are unchanged.
- Order: `seam` first. Then `agent-user` and `registry` side by side.
  `run-mode` follows `registry`. `follow`, `limits`, `cost-pane`,
  `name-check` and `guide` come next. `fake-cli` and `fake-end-to-end` are
  last.
- Changed for the owner's note:
  - `run-mode` amends ADR-0009 with the owner's words and brings ADR-0069,
    arc42 6, SYS-164 and `feature.md` in line.
  - `follow` prints the read-only first line for a CLI without live chat.
  - The template and the guide make interactive mode the goal.
  - The fake has a live chat that echoes typed text, and the end-to-end story
    types into it.
- ADR-0009 is NOT amended yet. Cut may change only the plan and this handoff,
  so the amendment is the first part of story `run-mode`.
- The UI section of issue #230 was NOT taken into account. The issue text in
  `/context` has no such section, the clone has none, and `gh` is not
  installed here.
- Nothing was run or tested. The clone has none of #229, F190 or #184.

## Assumptions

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

The issue's words, owner, 2026-12-28: "I also want to be able to extend with a
third or forth cli like codex, claude. There shall be an easy way to expand
b42." And: "I also do not want a vendor lock in!" Proof with a fake CLI (owner,
2026-12-28).

The owner's note on this rerun: "Amend ADR-0009 with the owner's words of
2026-12-28: the run pane is the live agent chat in the container, typed into
directly, for every agent; no vendor lock-in. SYS-164 stays only as a
fallback: the pane's first line says the CLI has no live chat yet and the view
is read only. The guide makes interactive mode the goal for every CLI. The fake
CLI gets an interactive mode that echoes typed text, so the acceptance proves
the live chat path. Take the UI section of issue #230 into account."

## Next

- QUESTION: What does the UI section of issue #230 say? It did not reach this
  step. Please paste it into a note and rerun Cut, or confirm the plan as is.
- QUESTION: Your words say "for every agent", but this plan builds no live chat
  for Codex; its pane says it is read only. Is that enough for #230, with
  Codex's live chat as its own feature?
- QUESTION: Without `B42_RUN_MODE=interactive` runs are headless, so no pane
  is a chat. Should interactive become the default? The plan does not change
  it.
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
