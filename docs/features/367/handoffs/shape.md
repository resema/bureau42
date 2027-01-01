# Handoff: Shape of feature #367

## State

- Drafted `docs/features/367/feature.md` with vision, assumptions and demo.
- Added StR-121 to StR-123 and SYS-190 to SYS-198. SYS-199 is unused.
- Reused StR-31, StR-32, StR-51, StR-91, StR-92 and the SYS listed in
  `feature.md`.
- No code changed, and nothing was built or tested.
- Nothing about Kimi's CLI was checked against a source. A search of the
  Markdown, Rust and TOML files for "kimi" and "moonshot" found nothing.
- Seen in the clone: the adapter methods of F230's story `seam` are there.
  The registry in `crates/b42-agents/src/lib.rs` is still a `match`, and the
  budget (`crates/b42-store/src/budget.rs`, `settings.rs`) names Codex only.
  No code outside the adapter crates and tests reads `api_hosts` or
  `login_forms`.

## Assumptions

- ASSUMPTION: Kimi 3 has a CLI that runs headless in the step container and
  takes an API key from an environment variable.
- ASSUMPTION: Kimi 3 is billed per token, so it gets money budgets per month
  and per day, with $10 a month when none is set.
- ASSUMPTION: the agent's id is `kimi`.
- ASSUMPTION: F230's story `limits` comes first, or this feature builds the
  budget per agent id itself.
- ASSUMPTION: the `decide` step and the chat panes stay on Claude.
- ASSUMPTION: the full list is at the top of `feature.md`.

## Owner answers

- 2026-12-31: "Add kimi 3 to codex milestone" (issue #367).
- 2026-12-31: the Kimi API key is the Keychain generic password with service
  `bureau42-kimi-api-key` (account: the owner's login), passed into the step
  container like Codex's key; it never goes into a file, the database, a log
  or a handoff (issue #367).

## Next

- QUESTION: Is Kimi 3 paid per token on an API key, or as a plan? A plan
  changes its limit and SYS-193 to SYS-195.
- QUESTION: Which money budgets should Kimi have per month and per day? Is $10
  a month without a setting right?
- Design: find the CLI's facts first. Without a headless CLI that runs in the
  container, the feature goes back to the owner.
- Cut: check what of F230 is merged by then, above all the story `limits`.
- The owner stores the key once:
  `security add-generic-password -s bureau42-kimi-api-key -a "$USER" -w`.
- The owner puts the feature into the Codex milestone with `b42 milestone add`;
  this step did not.
