# Design: Kimi Code CLI as a third agent CLI

Status: built with the adapter, 2026-12-31 (F367). A step routes to it
with `agent = "kimi"` in the `[agent]` table, like Codex. This design
mirrors `docs/design/codex-cli-adapter.md`; the seam (`b42-agent`,
ADR-0016) is unchanged — a third CLI is one adapter crate, one registry
arm and one image install step, as feature 230 promised.

Facts: `[v]` verified on this machine (`kimi --version` 2.11.1 and real
runs, 2026-12-31), `[d]` from the public docs cited in §Sources,
`ASSUMPTION` is the repo rule for anything else. The Keychain item's
value was never read; its existence was checked with
`security find-generic-password -s bureau42-kimi-api-key` (no `-w`).

## 1. What Kimi adds

Moonshot AI's Kimi Code CLI (`kimi`) is a Node CLI in the same shape as
Claude Code and Codex: a managed subscription login or an API key, a
headless print mode with a JSON event stream, sessions it names itself.
bureau42 runs it on a Moonshot API key (`api.moonshot.ai`), so a run is
billed per token and asks the money budget, not the plan window
(ADR-0070), exactly like Codex.

## 2. How a Kimi step runs

Headless only, like Codex; the adapter refuses `RunMode::Interactive`.
One prompt, non-interactive:

```text
kimi -p --file /home/claude/.kimi-code/prompt.md --output-format stream-json [-m <alias>]
```

- `kimi -p [prompt]` runs one prompt non-interactively; `-p` uses auto
  permissions, and it conflicts with `--yolo`/`--auto`/`--plan`, so no
  approval flag is passed or possible [d] [v].
- `--output-format stream-json` makes stdout a stream of JSON lines;
  thinking and tool progress stay on stderr [d] [v].
- The prompt travels as a home file, read with `-p --file`: on 2.11.1 a
  prompt argument starting with `-` is read as an option, and `kimi -p
  -- ...` fails with "unknown command" [v], so the argv route Codex
  takes (`--`, prompt last) does not exist here. `--stdin` reads nothing
  because the runner starts the container with stdin closed
  (`crates/b42-runner/src/runtime.rs`). The file is the one prompt
  source that cannot be misparsed [v] [d].
- `-m <alias>` picks a model alias from the config; only passed when the
  step names a model [d]. The adapter's default model is empty: the home
  config's `default_model` (`kimi-k3`) decides. Kimi has no effort flag
  (`kimi --help` shows none) [v], so the default effort is empty.
- Exit codes: 0 ok; 1 invalid arguments, model authentication not ready
  or execution error [d].

## 3. Auth: the API key travels in the environment

Credential: `CredentialSpec { env: "KIMI_API_KEY", keychain_item:
"bureau42-kimi-api-key", label: "Kimi API key" }`, stored by the owner
with `security add-generic-password -s bureau42-kimi-api-key -a "$USER"
-w`. The runner passes it as the container's `KIMI_API_KEY`, never on
the argv.

Kimi does not read API keys from the shell environment by itself:
credential variables are read from `config.toml`, and a provider's
`api_key_env` is the documented exception — the CLI then reads the key
from that variable per request [d]. So the adapter ships the run's home
config `.kimi-code/config.toml`:

```toml
telemetry = false
default_model = "kimi-k3"

[providers.moonshot]
type = "kimi"
base_url = "https://api.moonshot.ai/v1"
api_key_env = "KIMI_API_KEY"

[models."kimi-k3"]
provider = "moonshot"
model = "kimi-k3"
max_context_size = 1048576
```

- Provider `type = "kimi"`, default base URL `https://api.moonshot.ai/v1`
  [d]; the `kimi-k3` model id was confirmed against `/v1/models` of the
  owner's key [v].
- `telemetry = false` is the persistent equivalent of
  `KIMI_DISABLE_TELEMETRY=1` [d]; it goes in the home config because
  `Launch` has no env mechanism and the runner puts only the credential
  in the child's environment.
- `KIMI_CODE_NO_AUTO_UPDATE=1` disables update checks [d], but no
  config-file equivalent is documented, so a run cannot disable them.
  ASSUMPTION: none exists.

## 4. The event stream

Recorded from a real run on this machine (fixture
`crates/b42-agent-kimi/tests/fixtures/print-stream.jsonl`, prompt "create
hello.txt, reply done"):

```text
{"role":"meta","type":"system.version","version":"2.11.1"}
{"role":"assistant","tool_calls":[{"type":"function","id":"Write_0_e3e0285c","function":{"name":"Write","arguments":"{\"path\":\"hello.txt\",\"content\":\"hello\"}"}}]}
{"role":"tool","tool_call_id":"Write_0_e3e0285c","content":"Wrote 5 bytes to hello.txt"}
{"role":"assistant","content":"done"}
{"role":"meta","type":"session.resume_hint","session_id":"session_441e75e6-...","command":"kimi -r session_441e75e6-...","content":"To resume this session: ..."}
```

The decoder (`b42-agent-kimi/src/decode.rs`) maps:

- `session.resume_hint` to `AgentEvent::Session` (the id the CLI chose;
  the first one counts, a repeated line adds nothing);
- an `assistant` line with content to `AgentEvent::TurnEnded`;
- everything else is ignored, as for the Codex decoder.

ASSUMPTION: a `-p` run is one turn, so one `TurnEnded` per run; a run
whose model answers with tool calls and no text still ends at the
resume hint.

### Token usage

No line of a real 2.11.1 run carries token usage, in stream-json or in
text mode: the CLI keeps usage (`inputOther`, `output`,
`inputCacheRead`, `inputCacheCreation`) in its internal session wire log
only [v]. So the decoder emits no `AgentEvent::Usage` and a run's
`cost_usd` is metered as 0 until the CLI reports usage on the stream.
ASSUMPTION: a future CLI version adds usage fields to the stream; the
decoder then maps them here per message, with the same count-once
discipline as the Codex decoder. Consequence for today: the kimi budgets
(`kimi_monthly_budget_usd` and so on) hold spend that is 0, and the
expected spend of a new run is the $1 fallback, as #190 has it for a
step with no history.

## 5. Budget: F190 generalized (F367)

The store's billed settings and the budget judge were Codex-specific;
they now take the agent:

- `settings::billed(agent)` reads `{agent}_monthly_budget_usd`,
  `{agent}_daily_budget_usd` and `{agent}_price` (`codex` and `kimi`;
  an unknown agent is an error). `settings::codex()` is unchanged on top
  of it.
- `budget::judge_billed(conn, agent, step, model)` judges under the
  run's own agent's keys and names that agent in its reasons; the spend
  query counts the runs of that agent only. `budget::judge` is the
  Codex wrapper, behavior unchanged.
- The runner's `judge_budget` passes the run's agent (`agent.id()`).

ASSUMPTION: the $10 default monthly budget without the key, the owner's
2026-12-27 assumption for Codex, holds for Kimi too. A step whose model
is empty (the adapter's default) waits with "no price", as for Codex;
prices are per model alias as configured, so `kimi_price."kimi-k3"`
funds the default model.

## 6. Image

`images/agent/Dockerfile` and `images/agent-rust/Dockerfile` install
`@moonshot-ai/kimi-code` (bin `kimi`), pinned as `ARG KIMI_VERSION` with
a `kimi --version` check in the same RUN, like `CODEX_VERSION`. Pinned
to 2.11.1: the version on the owner's machine and the one the fixture
was recorded with (npm latest is 2.12.0). Verified: the image builds on
the Alpine base (arm64) and `kimi --version` runs in it; not tried on
x86-64.

## 7. Tests

- The contract suite (`b42_agent::contract::assert_adapter`) runs
  against the recorded fixture; usage totals are zero (§4).
- `tests/kimi.rs` mirrors `tests/codex.rs`: argv golden, no secret on
  the argv, capabilities honest, decoder over the fixture, the home
  config's `api_key_env` and `telemetry = false`.
- `crates/b42-store/tests/budget_kimi.rs` covers the kimi budget keys;
  all existing Codex budget tests pass unchanged.

No live CLI in CI, as for Codex: a manual `b42 step run` on a step with
`agent = "kimi"` is the acceptance, once the owner has put a trivial
step on Kimi.

## 8. Out of scope

- Interactive Kimi runs, permission prompts and plan readings (the CLI
  offers approval modes, but nothing was verified for a hook protocol).
- Session resume (`kimi -r <id>`): the runner starts a fresh run per
  step, as for Codex.
- Sub-agents, skills and web tools of the CLI: the container and its
  egress list are the boundary, as for the other CLIs.
- Metering cost from Kimi's internal session wire log instead of the
  stream.

## Sources

- `kimi --help` and `kimi -p --help` (2.11.1) and real `kimi -p
  --output-format stream-json` runs, 2026-12-31: event shapes, the
  missing usage, the `--` and dash-prompt failures, `--file` working
  headless, the `/v1/models` list.
- Kimi command reference (print mode, flag conflicts, exit codes):
  <https://www.kimi.com/code/docs/en/kimi-code-cli/reference/kimi-command.html>
- Providers and models (`api_key_env`, credential priority, the `kimi`
  provider's base URL and key names):
  <https://www.kimi.com/code/docs/en/kimi-code-cli/configuration/providers.html>
- Environment variables (keys not read from the shell,
  `KIMI_CODE_HOME`, `KIMI_DISABLE_TELEMETRY`, `KIMI_CODE_NO_AUTO_UPDATE`):
  <https://www.kimi.com/code/docs/en/kimi-code-cli/configuration/env-vars.html>
- Configuration files (config.toml location and fields, `telemetry =
  false`, `default_model`, the `providers` and `models` tables):
  <https://www.kimi.com/code/docs/en/kimi-code-cli/configuration/config-files.html>
- `npm view @moonshot-ai/kimi-code` (package, bin, versions), 2026-12-31.
