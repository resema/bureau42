# Agent image: headless Claude Code with what the demo project needs (git, uv and Python).
# No Go and no Rust toolchain. Same Claude Code pin and install pattern as the spike image.
FROM alpine:3.22
RUN apk add --no-cache nodejs npm git bash ripgrep make uv python3 \
	&& adduser -D -u 1000 claude
ARG CLAUDE_CODE_VERSION=2.1.352
RUN npm install -g @anthropic-ai/claude-code@${CLAUDE_CODE_VERSION} \
	&& node "$(npm root -g)/@anthropic-ai/claude-code/install.cjs" \
	&& claude --version \
	&& npm cache clean --force
USER claude
ENV HOME=/home/claude
WORKDIR /work
