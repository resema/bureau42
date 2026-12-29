# ADR-0048: A marked question in a handoff holds the work

- Status: proposed (`ASSUMPTION` throughout; the owner approved the intent of
  #201, not this text)
- Requirements: SYS-140 to SYS-146
- Widens: ADR-0002 (a marked question also asks the owner and holds the bug)
- Keeps: ADR-0005 (Shape asks nothing)

## Context

A step could end with a question for the owner that nothing read (#196). The
handoff is free text with four sections (SYS-32). Lanes are state machines in
`b42d`; each keeps its own row and one Inbox item of its own. A lane waits for
CI on a commit it has stored, and in this repository a second push to a lane
branch cancels the CI run of the first (`ci.yml`, `cancel-in-progress`, called
by `lanes.yml`).

## Decision

1. **Marker.** A question is a list item in `## Next` that starts with
   `QUESTION:`. Plain code reads it; no agent reads free text.
2. **Rows of their own.** Each question is a row in a new table `questions`
   and one Inbox item of kind `question`. The lane writes rows and items in the
   same transaction that saves the accepted step's result. The lane's own
   `inbox_item_id` is not used.
3. **One gate in the lanes.** Before a lane starts an agent step, raises or
   passes T1 or T2, or queues a pull request, it asks one function whether the
   work has a question that is not settled. CI waits and queue polls are not
   gated. The merge queue and the runner do not change.
4. **The daemon writes the answer, at the gate.** When all questions of a
   handoff are answered, the gate commits them into `## Owner answers` on the
   branch, then lets the lane go on. It does not commit when the answer arrives,
   because the lane may be waiting for CI on the head.
5. **The answer also goes into the prompt.** Every later agent step of the work
   gets the questions and answers in its context pack.

## Alternatives not taken

- **The lane's `inbox_item_id` and a new state.** A handoff can hold several
  questions, the last step of a lane has no next state, and each of the four
  lanes would need new states.
- **A hold in the runner**, like the plan window. It stops agent steps, but
  not T1, T2 or the merge.
- **A hold in the merge queue.** The lanes decide when to queue; one gate
  there is enough, and the queue stays unaware of lanes.
- **The answer in the prompt only.** The handoff on the pull request would
  still say `none`.
- **Committing when the answer arrives.** It can cancel the CI run a lane
  judges, which then reads as a failed proof.

## Consequences

- A question in a Fix, Build, Resolve or Accept handoff delays a pull request
  whose CI may be green.
- The daemon becomes an author on lane branches and on `feature/<n>`. Its
  commit touches one handoff file. Stored proof commits (`red_sha`,
  `green_sha`) keep their meaning; the head is then one commit further.
- CI runs once more on the new head before the merge.
- A question written without the marker is still missed.
- SYS-26, SYS-43 and SYS-56 are narrowed as SYS-145 says.
