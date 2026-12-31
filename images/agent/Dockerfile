# Agent image: headless Claude Code and Codex CLI with what the demo project needs (git, uv and
# Python). No Go and no Rust toolchain. Same Claude Code pin and install pattern as the spike image.
# Which CLI runs a step is the config's choice (`[agent]` in bureau42.toml), not the image's.
FROM alpine:3.22
RUN apk add --no-cache nodejs npm git bash ripgrep make uv python3 \
	&& adduser -D -u 1000 claude
# Exact pin, not `latest`: a run must be reproducible (its cost and input hash depend on the CLI).
# The newest release when pinned (owner, 2026-12-25), not the slower stable channel.
ARG CLAUDE_CODE_VERSION=2.1.358
RUN npm install -g @anthropic-ai/claude-code@${CLAUDE_CODE_VERSION} \
	&& node "$(npm root -g)/@anthropic-ai/claude-code/install.cjs" \
	&& claude --version \
	&& npm cache clean --force
# Codex CLI. The package name `@openai/codex` (bin `codex`, version 0.180.0 as installed on the
# owner's machine) is confirmed with `npm view @openai/codex@0.180.0`. Verified: the build and
# `codex --version` work on this Alpine base (arm64); not tried on x86-64.
ARG CODEX_VERSION=0.180.0
RUN npm install -g @openai/codex@${CODEX_VERSION} \
	&& codex --version \
	&& npm cache clean --force
# Kimi Code CLI. The package name `@moonshot-ai/kimi-code` (bin `kimi`) is confirmed with
# `npm view @moonshot-ai/kimi-code@2.11.1`; 2.11.1 is the version on the owner's machine and the
# one the adapter's fixture was recorded with. Verified: the build and `kimi --version` work on
# this Alpine base (arm64); not tried on x86-64.
ARG KIMI_VERSION=2.11.1
RUN npm install -g @moonshot-ai/kimi-code@${KIMI_VERSION} \
	&& kimi --version \
	&& npm cache clean --force
USER claude
ENV HOME=/home/claude
WORKDIR /work
