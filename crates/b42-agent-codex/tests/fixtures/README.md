# Codex fixtures

`exec-json.jsonl`: ASSUMPTION: not recorded from a real run. Codex was
not logged in on the machine that built the adapter, so this is written
from the event format in the public docs
(<https://learn.chatgpt.com/docs/non-interactive-mode>): the example
shapes of `thread.started`, `item.*` and `turn.completed`, plus a second
turn and one non-JSON line.

Replace it with a recording of a real `codex exec --json` run (version
0.180.0, secrets scrubbed) once the owner has stored a Codex API key,
and keep the tests' expectations if the shapes agree.
