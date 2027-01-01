# Design: Codex CLI as an alternative to Claude Code

Status: decided, 2026-12-24. The owner took every recommendation of §1,
except Q5, where the owner chose B: the pure refactor S1 starts now.
Owner's words (2026-12-24): start the Codex integration, with
"clear package separation and good Rust patterns used to minimize duplication
and complicated specific handling". Earlier notes: later bureau42 chooses the
CLI and model per step from recorded results (not now, but this design must
not block it); no OpenRouter. Docs only: no code in this pull request.
Draft ADR: [ADR-0016](../arc42/09-decisions/ADR-0016-agent-cli-adapter-seam.md).
Facts about Codex come from `codex --version` (0.180.0) and `codex exec
--help` on this machine and from the sources in §A; anything not verified is
`ASSUMPTION`. Codex is installed here but **not logged in** (`codex login
status`: "Not logged in"), so no Codex run was made for this design.

## 1. What you decide

**Owner, 2026-12-24:** "all recommendations on #75" with the orchestrator's Q5:
Q1 A, Q2 A, Q3 A, Q4 A, **Q5 B** (S1 now, before G3 B3 and B4 start, so they build
on the seam), Q6 A. Q3's order stays the recorded ranking for the later chooser.

Each question has options; the **bold** one is recommended.

### Q1 — Where is the seam?

| Option | Means |
| --- | --- |
| **A. Core crate `b42-agent` with a trait, one crate per CLI, the runner depends only on the core** | Package separation as you asked; a CLI is added or removed without touching the runner. Dynamic dispatch (`&dyn AgentCli`) |
| B. Keep `b42-runner`, add `if kind == Codex` where the two differ | Smallest first diff; the second CLI is spread over six files and the store |
| C. One enum `Agent { Claude, Codex }` with `match` in the runner | One crate; every new CLI edits the runner; the runner knows both CLIs |

### Q2 — Codex login: ChatGPT plan or API key?

| Option | Means |
| --- | --- |
| **A. API key first (`CODEX_API_KEY` in the environment of one run), plan login later** | Documented for automation ([auth](https://learn.chatgpt.com/docs/auth), [non-interactive](https://learn.chatgpt.com/docs/non-interactive-mode)); the key travels like our Claude token (Keychain item, env of the child, never on a command line, redacted). Costs API money per token, and no plan percentage exists to guard |
| B. ChatGPT plan login | Uses the subscription; credentials are `~/.codex/auth.json` (or the OS credential store), a file with tokens that must be mounted into every container. `ASSUMPTION`: parallel runs sharing one refreshed token file race; not tested |
| C. Both, chosen in config | The adapter supports `auth` set to `api_key` or `chatgpt`; costs the work of B |

### Q3 — What is "best result"?

| Option | Means |
| --- | --- |
| **A. Record four measures per run and rank by them in this order: first-time pass (the step's CI or check passed on the first run), owner touches (inbox answers), cost, wall time** | Fits what G1 to G3 already count (principle 7, the zero-touch bars). The order is `ASSUMPTION` and is a proposal for the later chooser; recording changes nothing if the order changes |
| B. Cost only | Simple; cheap and wrong answers win |
| C. Decide the definition before recording anything | Delays slice S5 for a question that recorded data answers better |

### Q4 — Manual or automatic choice per step?

| Option | Means |
| --- | --- |
| **A. Manual now: `bureau42.toml` names agent, model and effort per step, with a default. Automatic later, as a pure function over recorded results, not part of this work** | The runner already gets `model` and `effort` per `StepSpec`; this adds `agent`. The recorded results (S5) are the data the later chooser needs; nothing in the seam blocks it |
| B. Automatic now | No data exists; the first result of a chooser with no history is a guess |

### Q5 — Timing against G3

| Option | Means |
| --- | --- |
| **A. Design now; the pure refactor (S1) after G3 slice B6 is merged; Codex adapter after that** | G3 B2 to B6 still change `runner.rs`, `runtime.rs` and `spec.rs`; a refactor in parallel is a merge conflict in each PR (as the log and compass conflicts of parallel increments) |
| B. Refactor now, in parallel with G3 | Faster Codex; every open G3 slice rebases onto a moved runner |
| C. Codex first as a quick `if`, refactor later | Violates your "no complicated specific handling"; the refactor then has two CLIs to untangle |

### Q6 — How does a Codex step run, headless or interactive?

| Option | Means |
| --- | --- |
| **A. Headless only first: `codex exec --json`, sandbox off inside the container (the container is the sandbox, as `claude -p --dangerously-skip-permissions` is today)** | `codex exec --help` says the bypass flag is "intended solely for running in environments that are externally sandboxed". No permission prompts, so no inbox items; the interactive pane, hook and status line stay Claude-only, expressed as `Capabilities` |
| B. Interactive from the start | Needs a Codex counterpart of the `PermissionRequest` hook and the status line; none is verified (§3). Blocks the first slice on research |

## Summary

Seven Claude-specific things live in `crates/b42-runner`; three of them leak
out: `Source::Claude` and `claude_pct` in `b42-store`, the cost pane in
`b42-board`, and the `/home/claude` user of the image and the herdr panes. The
plan: a core crate `b42-agent` with one trait `AgentCli` and one normalised
event, usage and outcome type; `b42-agent-claude` receives today's code
unchanged; `b42-agent-codex` is new. The runner stops knowing any CLI. Four
slices: a pure refactor (S1), a shared contract test suite and fake (S2), Codex
headless behind config (S3), `agent` recorded in runs and usage (S4), and
recorded results per CLI and model (S5). Choosing automatically is left out.

## 2. Survey: what is Claude-specific today

Grep for `claude` over the workspace (excluding `docs/`) finds 28 Rust files,
`images/agent/Dockerfile`, `herdr/README.md`, `scripts/look-refresh.py`, one
migration comment each in `0015` and `0023`. Who depends on what:

| Where | What is Claude-specific | Who depends on it |
| --- | --- | --- |
| `b42-runner/src/runtime.rs` | `claude_command`, `claude_interactive_command` (flags `-p`, `--output-format stream-json`, `--dangerously-skip-permissions`, `--permission-mode`, `--allowedTools`, `--session-id`, `--setting-sources`); `INTERACTIVE_ALLOWED_TOOLS`; `claude_config_json` (`~/.claude.json`); `TOKEN_ENV = CLAUDE_CODE_OAUTH_TOKEN`; Keychain item `bureau42-claude-token` (`KeychainToken`); `HOME=/home/claude` and the mount in `DockerCli::run_args`. Generic in the same file: `ContainerRuntime`, `ContainerSpec`, `DockerCli`, `RunMode`, `Secret` | `runner.rs`, `cli.rs`, `lost.rs`, `fake.rs`, tests |
| `b42-runner/src/permission.rs` | `PermissionRequest` hook script and `settings_json` for `claude --settings`; request JSON is Claude's (`tool_name`, `tool_input`, decision JSON on stdout). Generic: the `<n>.request.json` / `<n>.answer` directory protocol and the inbox items | `runner.rs` (watch), `b42-inbox` items of kind `permission`, board |
| `b42-runner/src/rate_limits.rs` | `statusLine` command that stores Claude's stdin JSON (`rate_limits.five_hour`, `seven_day`); parsing sits in `b42-store/src/usage.rs` (`parse_reading_file`) | `runner.rs`, `plan_usage_readings` (migration 0023), the guard |
| `b42-runner/src/session.rs` | Session transcript: `<home>/.claude/projects/*/<session-id>.jsonl`; line shape (`type`, `message.content`) for "turn ended" and `user_text` (what the owner typed) | `runner.rs` interactive loop, typed-text rerun input (SYS-9 A) |
| `b42-runner/src/usage.rs` | Parses stream-json `message.usage` with per-message-id dedup; cache write 5 min and 1 h; ADR-0040 weights by model name (`opus`, `sonnet`, `haiku`) producing `plan_usage` | `StepOutcome.usage`, `step_runs`, the budget and the cost pane |
| `b42-runner/src/follow.rs` | Renders stream-json lines (`assistant`, `tool_use`) for `b42 run follow` | CLI, board |
| `b42-runner/src/spec.rs` | `DEFAULT_MODEL = claude-sonnet-5-6`; `model`, `effort` strings; `input_hash` | G1 to G3 step callers (`b42-bug`, `b42-feature`) |
| `b42-runner/src/runner.rs` | Orchestration (generic) calling all of the above; `typed_text_of_last_run`; config install under `.claude` | everything that runs a step |
| `b42-runner/src/error.rs` | `RunnerError::UsageGuard` carries `basis: Source` | `b42d`, board |
| `b42-runner/src/fake.rs`, `lost.rs`, `workspace.rs` | Fake runtime emits Claude stream-json; `lost` and `workspace` are generic (container and git) | tests of runner, bug, feature |
| `b42-store/src/usage.rs` (+ `0023`) | `Source::Claude`, `claude_pct`, `Reading` of `five_hour` and `seven_day` | guard, `b42-board` |
| `b42-board/src/cost.rs`, `cost_render.rs` | Line "plan window 42 % (claude)"; Claude model names in demo data | owner's view |
| `b42-herdr/src/panes.rs`, `layout.rs` | Interactive panes attach by Claude session id; detach-key choice because of Claude's input (`ASSUMPTION` comment); layout titles | herdr runs pane |
| `b42-bug/src/handoff.rs` | Only a test string (`Co-Authored-By: Claude`) | none |
| `b42-wire/tests/agent.rs` | Fixture `spike_usage.stream.jsonl` and model name | wire contract |
| `images/agent/Dockerfile` | `npm install -g @anthropic-ai/claude-code@2.1.358`, user `claude` | every run |
| `playbooks/` | No hit for `claude`; prompts are CLI-neutral. `ASSUMPTION`: this stays true (the playbooks are the prompts) | steps |

Two kinds of coupling matter. **Wire coupling:** the runner reads Claude's
output formats (stream-json, session JSONL, status-line JSON). **Name
coupling:** a `claude` user, `.claude` dir and `Source::Claude` that only exist
because there was one CLI. The first kind goes into adapters; the second is
renamed or made data (`agent` column, a neutral home user).

## 3. What Codex CLI offers

Each row: what we need, what Codex provides, source. `[v]` verified on this
machine (`codex-cli 0.180.0`), `[d]` from the public docs, `A` is `ASSUMPTION`.

| Need | Codex | Source |
| --- | --- | --- |
| Headless run | `codex exec [PROMPT]`; prompt from stdin with `-`; `resume <id>`, `fork`, `review` subcommands | [v] `codex exec --help` |
| Event stream | `--json` prints JSONL: `thread.started` (`thread_id`), `turn.started`, `item.started` / `item.completed` (`item` with `id`, `type` such as `command_execution`, `agent_message`, `reasoning`, `file_change`, `mcp_tool_call`, `web_search`, plan updates), `turn.completed` (`usage`: `input_tokens`, `cached_input_tokens`, `output_tokens`, `reasoning_output_tokens`), `turn.failed`, `error` | [d] [non-interactive](https://learn.chatgpt.com/docs/non-interactive-mode); `--json` [v] |
| Final message | `-o, --output-last-message <FILE>`; `--output-schema <FILE>` for a JSON-shaped answer | [v] |
| Model, effort | `-m, --model`, `--effort <LEVEL>`, `--reasoning-summary`, `--verbosity`, `--service-tier`, profiles `-p` | [v] |
| Sandbox | `-s` with `read-only`, `workspace-write` or `danger-full-access` (exec default: read-only); `--dangerously-bypass-approvals-and-sandbox` "intended solely for … externally sandboxed" environments; `--approve-for-me` (automatic review) | [v] help, [d] |
| Approvals / permission hook | `--approvals-reviewer` with `user` or `auto-review` exists for "on-request or granular approvals in local exec". No counterpart of Claude's `PermissionRequest` hook script found; hooks exist (`--dangerously-bypass-hook-trust`) but their events and answer protocol are not verified | [v] help; hook shape `A` |
| Working root, extra dirs | `-C, --cd`, `--add-dir`, `--skip-git-repo-check` | [v] |
| Config isolation | `--ignore-user-config` (auth still from `CODEX_HOME`), `--ignore-rules`, `--strict-config`, `CODEX_HOME` | [v] help, [d] |
| Session files | `--ephemeral` disables them. Default location `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` | location `A` (not seen: nothing in `~/.codex` yet, and the owner's config was not touched) |
| Resume | `codex exec resume <SESSION_ID>` / `--last`; reuses cwd and sandbox of the session | [d] |
| Session id chosen by caller | No flag like Claude's `--session-id` found; the id arrives in `thread.started` | [v] help (no such flag), [d] |
| Token usage | `turn.completed.usage` (above). No cache-write split, no price. Whether `usage` is per turn or cumulative: `A` per turn | [d] |
| Plan rate limits | Claude gives them to a status-line command. For Codex: `A` the interactive UI and the rollout file carry a `token_count` event with primary and secondary windows (`used_percent`, `resets_at`); not verified, and not known for `exec --json` | `A` |
| Auth | ChatGPT sign-in (subscription) or API key (usage-based API prices). Stored in `~/.codex/auth.json` or the OS credential store (`cli_auth_credentials_store`: `file`, `keyring`, `auto`, `ephemeral`). Headless: `codex login --device-auth`, piping the key into `codex login --with-api-key`, `CODEX_API_KEY` for one `exec`, `--with-access-token` (Enterprise) | [v] `codex login --help`, [d] [auth](https://learn.chatgpt.com/docs/auth) |
| `AGENTS.md` | Codex reads `AGENTS.md` from the repo; Claude reads `CLAUDE.md` (this repo's `CLAUDE.md` is `@AGENTS.md`, so both see one file). Layering and size limits: `A` | `A` |
| Container | Node CLI (`npm i -g @openai/codex`, package name `A`); no GUI needed for `exec`; needs network to OpenAI. Linux sandbox inside Docker may not work (`A`), so Q6 A turns it off | `A` |

What this means for the seam: the stream is richer per item than Claude's (one
`turn.completed` per turn instead of a usage on each message), so the adapter
decoder must be **stateful**; Codex gives no caller-chosen session id, so the
adapter, not the runner, learns the id from the stream; plan limits and a
permission hook are not verified, so they are **capabilities** an adapter may
lack, and the usage guard must cope with "no plan reading" (it already does: the
estimate is its fallback).

## 4. Proposed crates

```text
b42-agent            core: trait, shared types, contract tests, fake adapter
b42-agent-claude     today's Claude code, moved, no behaviour change
b42-agent-codex      new
b42-runner           container, workspace, run loop; depends on b42-agent only
b42 / b42d           build the registry from config; depend on all three
```

Dependency rule: adapters depend on `b42-agent` and on no other bureau42 crate
except what they must (the permission adapter needs nothing from `b42-inbox`:
the runner owns inbox items). The `b42-store` usage parsing for Claude's
status-line JSON moves into the Claude adapter, which returns a neutral
`PlanReading`; the store keeps tables and the guard arithmetic, with no CLI
parser.

Why not enum dispatch: an `enum Agent { Claude(..), Codex(..) }` has to live
where both adapters are visible, so the runner would depend on both, or a
registry crate above would have to re-export it. A trait object keeps the
runner on the core alone, allows the fake adapter and a third CLI without
touching the core, and costs one virtual call per output line. The trait is
object safe (no generics, no `async fn`; the runner already owns the async
loop and calls the trait with plain data).

### The trait

Sketch, not final signatures:

```rust
/// Which CLI. A string in config and in the `agent` column.
pub struct AgentId(&'static str);

pub trait AgentCli: Send + Sync {
    fn id(&self) -> AgentId;
    fn capabilities(&self) -> Capabilities;

    /// Everything the container needs to start this CLI for one step:
    /// argv, env names, files to place in the run's home, mounts.
    fn launch(&self, req: &StepRequest, mode: RunMode) -> Result<Launch>;

    /// Where the credential comes from (Keychain item, env name).
    fn credential(&self) -> CredentialSpec;

    /// A fresh decoder for one run: turns output lines into events.
    fn decoder(&self) -> Box<dyn EventDecoder>;

    /// Interactive only: the file the CLI writes its transcript to, to tail.
    fn transcript(&self, home: &Path, session: &SessionRef) -> Option<TranscriptSource>;

    /// Plan units of this usage for this model. `None` if the CLI has no plan.
    fn plan_units(&self, model: &str, usage: &Usage) -> Option<f64>;

    /// Final classification from the exit, the events and the stderr tail.
    fn outcome(&self, exit: &ContainerExit, seen: &RunSummary) -> AgentOutcome;
}

/// Stateful, one per run (dedup of repeated usage lives here).
pub trait EventDecoder: Send {
    fn feed(&mut self, line: &str) -> Vec<AgentEvent>;
}
```

Shared types in `b42-agent`:

```rust
pub struct StepRequest { pub prompt: String, pub model: String,
    pub effort: Effort, pub budget_tokens: u64, pub wall_timeout: Duration,
    pub workdir: PathBuf, pub context_dir: Option<PathBuf>,
    pub tools: ToolPolicy }          // neutral: allow edits, allow git/uv, no web

pub enum AgentEvent {
    Started { session: SessionRef },          // Claude: given; Codex: thread_id
    Text(String), ToolCall { name: String, summary: String },
    Usage(Usage),                              // delta, already de-duplicated
    Plan(PlanReading),                         // used share + reset, when known
    TurnEnded, UserText(String),               // UserText: the owner typed
    Failed(AgentError),                        // limit, auth, refused, crashed
    Other,                                     // seen, not needed
}

pub struct Usage { pub input: u64, pub output: u64, pub cache_read: u64,
    pub cache_write: u64, pub reasoning: u64, pub turns: u64 }
pub enum AgentOutcome { Succeeded, BudgetExceeded, TimedOut, UsageLimit,
    AuthFailed, Failed(String) }
pub struct Capabilities { pub interactive: bool, pub permission_prompts: bool,
    pub plan_readings: bool, pub chooses_session_id: bool }
```

Reasons for the shape:

- **One output type, no per-CLI branch.** `follow.rs`, the budget meter, the
  cost pane and the guard consume `AgentEvent` and `Usage` only.
- **`Launch` carries files**, so each adapter's hook script, status-line script
  and config (`.claude.json`, a Codex `config.toml`) are data the runner writes
  blindly into the run's home. The runner has no `claude_config_json`.
- **`ToolPolicy` is neutral** (edit files, run `git` and `uv`, no web, no
  sub-agents); each adapter maps it to its own flags (`--allowedTools`
  patterns for Claude; sandbox and approval mode for Codex).
- **`Capabilities`, not `if`.** The runner starts the permission watcher when
  `permission_prompts` is true, the plan poller when `plan_readings` is true,
  and refuses `RunMode::Interactive` for an adapter without `interactive`
  (a typed `RunnerError`, exit 3 as SYS-9).
- **`SessionRef`** is an opaque string the adapter produced; the runner stores
  it and herdr attaches with it. Claude adapters return the id the runner
  passed; Codex returns the `thread_id` it read.
- `plan_units` replaces the ADR-0040 weights in the runner. The unit stays
  "pu" for Claude. For Codex under an API key it is `None` (cost is in USD, not
  plan share); `ASSUMPTION`: the store keeps a `cost_usd` next to `plan_usage`
  when an adapter can say it (decide in S4, not now).

### Selection by config

`bureau42.toml` (names `ASSUMPTION`):

```toml
[agent]
default = "claude"            # registry key

[agent.steps.test]            # per step override; absent means default
agent = "codex"
model = "..."
effort = "medium"
```

`b42d` reads it once, builds `Registry { agents: BTreeMap<AgentId, Arc<dyn
AgentCli>> }`, and passes `&dyn AgentCli` with each `StepSpec`. `StepSpec`
gets `agent: AgentId`; the input hash includes it (a rerun on another agent is
new input, principle 7). An unknown id is a config error at start, not at run.

## 5. What moves where

| Today | Goes to | Change |
| --- | --- | --- |
| `runtime.rs`: `claude_command`, `claude_interactive_command`, `INTERACTIVE_ALLOWED_TOOLS`, `claude_config_json`, `interactive_settings_json` | `b42-agent-claude` (`launch`) | Moved; output compared byte for byte in a test |
| `runtime.rs`: `TOKEN_ENV`, `KeychainToken` | `b42-agent-claude` (`credential`); `KeychainToken` becomes a generic `Keychain { item }` in the runner | Item name from `CredentialSpec` |
| `runtime.rs`: `ContainerRuntime`, `ContainerSpec`, `DockerCli`, `RunMode`, `Secret`, idle grace | stays in `b42-runner` | `/home/claude` becomes a constant `AGENT_HOME`; image user renamed in S1 or kept (decide there) |
| `permission.rs`: hook script, `settings_json`, `describe` | `b42-agent-claude` | The directory protocol and inbox raising stay in the runner as `PermissionWatch` |
| `rate_limits.rs`: script, `status_line_json` | `b42-agent-claude` | `RateLimitWatch` stays in the runner, reads `PlanReading` from the adapter's file |
| `b42-store/src/usage.rs`: `parse_reading_file`, `Source::Claude`, `claude_pct` | parser to `b42-agent-claude`; `Source` becomes `Source::Plan(AgentId)`; `claude_pct` becomes `plan_pct` | Migration for the column and enum text (S4) |
| `session.rs` | `b42-agent-claude` (`transcript`, decoder of session lines) | `SessionTail` generic over a path and a line decoder, kept in the runner |
| `usage.rs` | `b42-agent-claude` (decoder, weights); `Usage` type to `b42-agent` | Same dedup logic and tests |
| `follow.rs` | `b42-runner`, over `AgentEvent` | Renders events, not stream-json; the Claude renderer moves into the decoder |
| `spec.rs` | `b42-runner` keeps `Step`, `StepSpec`; `DEFAULT_MODEL` to config | adds `agent` |
| `runner.rs` | stays; takes `&dyn AgentCli` | No `claude_*` import left |
| `error.rs` | stays; `UsageGuard.basis` becomes the neutral `Source` | |
| `fake.rs` | `b42-agent` (`FakeAgent`, `FakeRuntime`) behind a `test-support` feature | Used by runner, bug and feature tests |
| `b42-board/src/cost*.rs` | stays; label from `Source` (agent id), no literal "claude" | |
| `b42-herdr` panes | stays; reads `SessionRef` and `Capabilities.interactive` | detach key stays `ASSUMPTION` until a second interactive CLI exists |
| `images/agent/Dockerfile` | one file, two build targets or one image with both CLIs (decided in S3); version pin per CLI as `ARG` | |
| new `b42-agent-codex` | `launch` (`codex exec --json -m … --effort … -C /work --dangerously-bypass-approvals-and-sandbox`, prompt from stdin), decoder for the §3 events, `credential` (`CODEX_API_KEY`), `outcome` | S3 |

## 6. Migration path

Each slice is one PR, based on `main`, and follows the usual rail.

| Slice | Content | Done when |
| --- | --- | --- |
| **S1 Pure refactor, Claude only** (now, Q5 B) | Create `b42-agent` and `b42-agent-claude`; move code per §5; runner takes `&dyn AgentCli`. No new feature, no migration, no config change | All existing tests pass unchanged; a golden test shows the Claude argv, home files and hook script are byte-identical to `main`'s; `git diff --stat` shows moves, not rewrites |
| **S2 Contract suite and fake** | `b42-agent::contract`: a function every adapter calls with its recorded fixture (event normalisation, usage dedup, outcome classes, launch has no secret on the argv, capabilities honest); `FakeAgent` | Claude passes; the fake passes; a deliberately wrong fake fails |
| **S3 Codex adapter, headless** | `b42-agent-codex`; image with Codex; `[agent]` config; auth per Q2; one recorded `exec --json` fixture from a real run | Contract suite passes for Codex; one real step (the Reproduce step of a seeded bug) runs on Codex and is recorded as a fixture; unverified rows of §3 are updated or kept `ASSUMPTION` |
| **S4 Record the agent** | `step_runs.agent` (default `claude`, migration `0024`, `ASSUMPTION`: next free number), `Source::Plan(agent)`, guard window per agent, cost pane shows the agent | Old rows read as `claude`; guard of one agent does not hold the other |
| **S5 Recorded results per CLI and model** | A read-only view: per `(agent, model, effort, step)` runs, first-time pass, touches, cost, wall time (Q3 A). `b42 results` and a cost-pane section | Needs no chooser; demonstrates that the data can answer "which agent for this step" |
| Later (not planned) | Automatic choice: a pure function from S5's data to an `AgentId` per step; manual override always wins | Separate design and ADR |

The reason for S1 before S3 is the owner's wish: the second CLI should land
into a seam, not into an `if`. S1 is risky only for
conflicts; S1 goes first, before G3 B3 and B4 change the runner (Q5 B).

## 7. Tests

- **Contract suite in `b42-agent`.** One generic function
  `fn check_adapter(a: &dyn AgentCli, fixtures: &Fixtures)` with: lines of a
  real recorded run decode to the expected events; usage after a repeated
  message equals usage once (dedup); `Started` carries a session; a limit
  message becomes `UsageLimit`, a bad token `AuthFailed`; `launch` never
  puts the credential value on the argv; files in `Launch` are relative and
  inside the home; `capabilities` match what `launch` supports (an adapter
  without `interactive` returns an error for `RunMode::Interactive`).
  Each adapter crate has one test that calls it with its own fixture.
- **Fakes.** `FakeAgent` emits scripted events; `FakeRuntime` (today's
  `fake.rs`) emits lines. Runner tests use these and need no CLI.
- **Golden test (S1 only).** The Claude `Launch` equals today's argv and
  files, kept as a fixture until S1 is merged.
- **Fixtures are recordings**, not hand-written: the Claude ones exist
  (`tests/fixtures/*.jsonl`); the Codex one is recorded in S3 (secrets scrubbed).
- **No live CLI in CI.** A manual `b42 step run --agent codex` is the S3
  acceptance, as it was for Claude.

## 8. Risks

| Risk | Handling |
| --- | --- |
| The trait is shaped by Claude, then Codex does not fit | The Codex facts of §3 were read before the sketch; S2's contract suite plus one real Codex fixture in S3 test it; the trait may still change in S3, with an open amendment of ADR-0016 |
| Codex event shapes change between versions (`0.180.0` is fast moving) | Pin the version in the image `ARG`; decoder ignores unknown events (`Other`); fixture records the version |
| No plan reading for Codex | `Capabilities.plan_readings = false`; the guard falls back to its estimate, as for Claude with an API key; with an API key the cost is money, not plan share (Q2) |
| `auth.json` shared by parallel containers (Q2 B) | API key first (Q2 A); test refresh behaviour before choosing B |
| Codex sandbox does not start inside Docker | Q6 A turns it off; the container is the boundary |
| Prompt differences: the playbooks were tuned on Claude | Playbooks are CLI-neutral text; results per agent are recorded in S5, so a worse pass rate is visible, not assumed away |
| S1 conflicts with G3 slices | Scheduled after B6 (Q5) |
| Over-abstraction: events that only one CLI emits | `Other` swallows them; add a variant only when a second consumer needs it |
| A permission hook for Codex is later wanted | It is a `Capabilities` flag and `Launch` files; the runner side (`PermissionWatch`) is already CLI-neutral after S1 |

## 9. Out of scope

- Choosing the CLI or model automatically (the seam allows it; S5 only
  records).
- OpenRouter or any other proxy; any third CLI. (F367, 2026-12-31: Kimi Code
  CLI is the third CLI, `docs/design/kimi-cli-adapter.md`.)
- An interactive Codex run, its permission hook and plan readings (until
  verified, Q6).
- Changing the playbooks, the step set or the rail.
- Cost in money (USD) as a first-class number; decided in S4 if wanted.
- Renaming the `claude` user in the image, if S1 shows it is risky; then it
  becomes its own slice.

## A. Sources

- `codex --version`: `codex-cli 0.180.0`; `codex exec --help`; `codex login
  --help`; `codex login status` ("Not logged in"); run 2026-12-24.
- Codex non-interactive mode: <https://learn.chatgpt.com/docs/non-interactive-mode>
  (redirect target of `developers.openai.com/codex/noninteractive`).
- Codex authentication: <https://learn.chatgpt.com/docs/auth>.
- Source repository: <https://github.com/openai/codex> (its `docs/exec.md` is a
  pointer to the page above).
- Claude Code status line: <https://code.claude.com/docs/en/statusline.md>
  (as cited in `crates/b42-runner/src/rate_limits.rs`).
- This repository at `09c7e29`: the files named in §2.

## B. S3 status (2026-12-24)

Built: `b42-agent-codex` (headless `codex exec --json`), `b42-agents` (the
`[agent]` table of `bureau42.toml` and the one name-to-adapter map), the Codex
install in `images/agent/Dockerfile`.

- Verified here: npm package `@openai/codex` 0.180.0 (`npm view`); the image
  builds on Alpine (arm64) and `codex --version` runs in it; every flag of the
  argv appears in `codex exec --help`.
- `ASSUMPTION`: the event fixture is written from the docs' format, not
  recorded; usage per turn, `input_tokens` including the cached part;
  `CODEX_API_KEY` alone authenticates `exec` with no `codex login`; `medium` is
  a valid `--effort`; the daemon reads its `[agent]` table only from the
  file `$B42_CONFIG` names (since G5.B5), or from
  `~/.config/bureau42/config.toml` when it is unset (#189); x86-64 Alpine.
- Not done (S4): the agent is not recorded per run, so a rerun of the same
  input on another agent is refused as the same input, and `b42 step follow`
  renders with Claude's decoder.
- Owner before the first real run: store the key in the Keychain item
  `bureau42-codex-api-key`, then a real run replaces the fixture.
