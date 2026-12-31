# syntax=docker/dockerfile:1

FROM oven/bun:1 AS web-builder
WORKDIR /src/web
COPY web/package.json web/bun.lock ./
RUN bun install --frozen-lockfile
COPY web/ ./
RUN bun run typecheck && bun run build

FROM rust:1.90-bookworm AS rust-builder
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
COPY --from=web-builder /src/web/dist web/dist
RUN cargo build --release -p listenlog-cli --features embed-ui

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
COPY --from=rust-builder /src/target/release/listenlog /usr/local/bin/listenlog

ENV LISTENLOG_DB=/data/listenlog.sqlite
EXPOSE 8787
VOLUME ["/data"]

HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8787/api/v1/health || exit 1

ENTRYPOINT ["listenlog"]
CMD ["serve", "--bind", "0.0.0.0:8787", "--trust-proxy"]
