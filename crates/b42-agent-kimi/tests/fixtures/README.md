# Kimi fixtures

`print-stream.jsonl`: recorded 2026-12-31 on this machine from one real
`kimi -p "Create a file named hello.txt containing exactly the word hello, then reply with exactly: done" --output-format stream-json` run (kimi-code 2.11.1, a scratch `KIMI_CODE_HOME` with the adapter's home config, the API key in `KIMI_API_KEY`). The prompt is trivial and the stream holds only the CLI's own lines; nothing was scrubbed because nothing personal is in it. The session id is the run's own, a random uuid.

The stream is the whole contract input: usage is all zero because no line of a real 2.11.1 run carries token usage (the CLI keeps it in its internal session wire log only).
