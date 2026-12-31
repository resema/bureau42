# Handoff: Test of story `agent-user`, feature #230

## State

- Tests only, no stubs, no production code, no fixture edited.
- Changed as the story lists them, to expect `/home/agent`:
  - `golden.rs::the_interactive_argv_is_what_main_produced`
  - `golden.rs::the_interactive_home_is_what_main_produced`
  - `rate_limits.rs::real_usage_the_settings_json_has_the_status_line_next_to_the_hook`
  - `interactive.rs::perm_the_interactive_command_adds_context_cd_and_the_permission_hook`
- New in `crates/b42-agent-claude/tests/golden.rs`:
  - `agent_user_agent_home_is_home_agent`
  - `agent_user_the_launch_files_and_commands_name_only_home_agent`
- New in `crates/b42-runner/tests/interactive.rs`:
  - `agent_user_the_container_of_a_run_has_home_agent_as_its_home`
  - `agent_user_the_agent_image_creates_the_user_agent`
  - `agent_user_the_rust_agent_image_creates_the_user_agent`
- Ran `b42-agent-claude` and `b42-runner`: 136 tests run, 127 passed, the 9
  above failed on the old home or user name, 1 skipped. Clippy on both passed.
- No scenario of the feature's acceptance demo is made to pass by this story
  alone, so none has a test here.

## Assumptions

- ASSUMPTION: the images are checked by reading their Dockerfiles. No test
  builds or starts an image.
- ASSUMPTION: each image keeps creating its user with `adduser` or `useradd`
  and an explicit `-u 1000`, with the name as the last argument.
- ASSUMPTION: each image ends as `USER agent` and sets `HOME=/home/agent` in an
  `ENV` line, as both do today with the old name.
- ASSUMPTION: "one install step per CLI with its exact pin" means one
  `npm install -g <package>@${<CLI>_VERSION}` per image, with one `ARG` holding
  a `major.minor.patch` version. The tests pin no version number.

## Owner answers

none

## Next

- Change `AGENT_HOME` in `crates/b42-agent/src/lib.rs`, the two commands and
  two scripts in `permission.rs` and `rate_limits.rs` (their comments too), and
  both Dockerfiles, including `CARGO_HOME` in `images/agent-rust`.
- `docs/arc42/09-decisions/ADR-0010-run-permissions-in-the-inbox.md` still
  names `/home/claude`. It is outside the story's paths.
- Images built before this change have no `/home/agent` user, so they need a
  rebuild after it (not tried here).
