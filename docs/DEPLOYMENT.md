# DEPLOYMENT.md — Self-Hosting, Docker & Litestream S3/R2 Guide

## 1. Local Single-Binary Run (Embedded CAD Web Console)

Build the frontend and embed `web/dist/` into the `listenlog` binary:

```bash
cd web && bun install && bun run typecheck && bun run build
cd .. && cargo build --release -p listenlog-cli --features embed-ui
./target/release/listenlog serve
```

- Default bind: `127.0.0.1:8787` (unauthenticated loopback with `Host` and `Origin`/`Sec-Fetch-Site` CSRF guards).
- Enable live scrobbling (`/1/submit-listens` & `/1/validate-token` for Pano Scrobbler, Web Scrobbler, Multi-Scrobbler, Navidrome, Jellyfin, rescrobbled):

```bash
export LISTENLOG_SCROBBLE_TOKEN="change-me"
export LISTENLOG_SCROBBLE_USER="yourname"
listenlog serve --enable-scrobble-api
```

---

## 2. Docker & Kubernetes (Headless or Embedded UI)

Non-loopback binds (`0.0.0.0:8787`) fail closed unless `LISTENLOG_API_TOKEN` is set (or `--unsafe-no-auth` is passed).

```bash
export LISTENLOG_API_TOKEN="strong-random-token"
export LISTENLOG_SCROBBLE_TOKEN="strong-scrobble-token"
docker compose -f deploy/docker-compose.yml up -d --build
```

- **Health probe**: `GET /api/v1/health` is exempt from auth and returns `200 {"status":"ok","user_version":2}` when unauthenticated.
- **Reverse proxy TLS**: Pass `--trust-proxy` behind Caddy/Nginx/Traefik so `X-Forwarded-Proto: https` sets `Secure` on the `listenlog_session` cookie.
- **Headless API/scrobbler only**: Add `--no-ui` to disable serving the embedded SPA.
- **Decoupled frontend**: Set `--cors-origin https://console.example.com` (`LISTENLOG_CORS_ORIGIN`). Cross-site `https://` origins automatically switch `listenlog_session` to `SameSite=None; Secure` and enforce strict `Origin` matching on mutating `/api/v1/*` routes.

---

## 3. Litestream S3 / Cloudflare R2 Backup & Restore

ListenLog's SQLite configuration (`WAL` mode, `synchronous = NORMAL`, `busy_timeout = 15000`, single writer actor, no live `VACUUM` or forced `TRUNCATE` checkpoints, and sibling `media/` outside SQLite) is directly compatible with [Litestream](https://litestream.io/).

### Restore on Cold Container Boot
```bash
litestream restore -if-replica-exists -config /etc/litestream.yml /data/listenlog.sqlite
```

### Replicate Live
Use the included `deploy/litestream.yml` and `deploy/docker-compose.yml` (`--profile litestream`):
```bash
docker compose -f deploy/docker-compose.yml --profile litestream up -d
```

> **Note on live scrobble WAL volume**: Because `POST /1/submit-listens` runs a debounced full-rebuild `run_dedupe`, increase `--scrobble-dedupe-debounce-secs` (e.g. `30`–`60`) on high-frequency scrobbling setups backed by Litestream to coalesce bursts into fewer WAL checkpoints.
