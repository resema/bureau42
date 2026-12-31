# Agent image for Rust repositories, named by their bureau42.toml (`image = "b42-agent-rust:dev"`):
# the agent CLIs, user and paths of images/agent plus Rust, cargo-nextest, a C toolchain and a
# Postgres 17 server for the tests (`b42-postgres` starts it).
#   docker build -t b42-agent-rust:dev images/agent-rust
# glibc (Debian), not musl: CI runs on glibc, trixie ships Postgres 17, and Rust and nextest
# have their best-tested builds there.
FROM rust:1.100.1-slim-trixie
RUN apt-get update \
	&& apt-get install -y --no-install-recommends nodejs npm git bash ripgrep make python3 curl \
		ca-certificates postgresql-17 libnss-wrapper \
	&& rm -rf /var/lib/apt/lists/* \
	&& useradd -m -u 1000 claude \
	&& rustup component add clippy rustfmt
# Exact pins, as in images/agent: change both together.
ARG CLAUDE_CODE_VERSION=2.1.358
RUN npm install -g @anthropic-ai/claude-code@${CLAUDE_CODE_VERSION} \
	&& node "$(npm root -g)/@anthropic-ai/claude-code/install.cjs" \
	&& claude --version \
	&& npm cache clean --force
ARG CODEX_VERSION=0.180.0
RUN npm install -g @openai/codex@${CODEX_VERSION} \
	&& codex --version \
	&& npm cache clean --force
# Kimi Code CLI, as in images/agent: change both together.
ARG KIMI_VERSION=2.11.1
RUN npm install -g @moonshot-ai/kimi-code@${KIMI_VERSION} \
	&& kimi --version \
	&& npm cache clean --force
# The version of .github/workflows/ci.yml.
ARG NEXTEST_VERSION=0.9.154
RUN set -eu; arch=$(uname -m); \
	case $arch in \
		aarch64) sum=991bd6d0abb41769429936b95e3ae3f925e61a6098cc205d73aca3b1bffabe80 ;; \
		x86_64) sum=4168dffaa1d41dd9490c7027e4f59fe654d0a139cebcc96bf418d42c7c4b0e31 ;; \
		*) echo "no cargo-nextest pin for $arch" >&2; exit 1 ;; \
	esac; \
	curl -fsSL -o /tmp/nextest.tgz "https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-${NEXTEST_VERSION}/cargo-nextest-${NEXTEST_VERSION}-$arch-unknown-linux-gnu.tar.gz"; \
	echo "$sum  /tmp/nextest.tgz" | sha256sum -c -; \
	tar -xzf /tmp/nextest.tgz -C /usr/local/bin; \
	rm /tmp/nextest.tgz; \
	cargo nextest --version
COPY --chmod=755 b42-postgres /usr/local/bin/b42-postgres
USER claude
# The run has an arbitrary uid: the registry goes into its mounted HOME, the build into the
# container's own /tmp (faster than a bind mount and not left in /work). The toolchain in
# /usr/local/rustup stays read-only. No debuginfo, as in CI: it halves link memory.
ENV HOME=/home/claude \
	CARGO_HOME=/home/claude/.cargo \
	CARGO_TARGET_DIR=/tmp/target \
	CARGO_PROFILE_DEV_DEBUG=0 \
	CARGO_PROFILE_TEST_DEBUG=0 \
	B42_TEST_DATABASE_URL=postgres://postgres:b42test@localhost:5432/postgres
WORKDIR /work
