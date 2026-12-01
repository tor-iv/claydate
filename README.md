# ClayDate

A pottery meetup calendar for the friends of Slo Slo Studio. Create meetups, RSVP, leave comments, and share photos from the kiln room.

Built as two small services:

- **`server/`: Rust API (axum + SQLite via rusqlite).** It owns all of the data: every read and write, photo uploads (resized with the `image` crate), photo serving, the calendar feeds, and Secret Santa (draw, PINs, lockout). It idles at about 5 MB of RAM and answers about 5k requests/s on 2 threads.
- **Next.js 16 UI (Tailwind v4).** It renders the pages and calls the API at `CLAYDATE_API_URL`, forwarding the visitor's `claydate-session` cookie (iron-session; Rust verifies it, Node writes it). Node never opens the database.

No cloud dependencies: just two containers and a volume.

---

## Local dev

Needs Node 22+, pnpm and a Rust toolchain (`rustup`). Run the two processes side by side:

```bash
pnpm install
pnpm api       # Rust API on http://127.0.0.1:3001 (reads the same env vars)
pnpm dev       # UI on http://localhost:3000; /api/* and /uploads/* are proxied to the API
pnpm seed      # optional: sample meetups and users
pnpm test      # vitest + cargo test (cargo test includes cross-checks against the TS code)
```

Both processes must share `SESSION_SECRET`. Put it in your shell (or `.env.local` for Next), for example `export $(grep SESSION_SECRET .env.local)` before `pnpm api`.

---

## Deploy

ClayDate runs as two Docker containers (`api` built from `server/Dockerfile`, `app` from `Dockerfile`) behind Caddy on a Hetzner VPS. Caddy sends `/api/upload`, `/api/feed/*`, `/api/meetup-ics/*` and `/uploads/*` straight to the API, and everything else to Next. A GitHub Actions workflow auto-deploys on every push to `main`.

### First-time server setup

```bash
# On the server
git clone <repo> /opt/claydate
cd /opt/claydate
echo "SESSION_SECRET=$(openssl rand -hex 32)" > .env   # keep this safe
docker compose --env-file .env up -d --build
```

### Auto-deploy (GitHub Actions)

Push to `main` → the workflow SSHes into the server and runs `docker compose up -d --build`.

Configure two repository secrets in **Settings → Secrets → Actions**:

| Secret | Value |
|---|---|
| `HETZNER_IP` | Public IPv4 of the server |
| `SSH_PRIVATE_KEY` | Private key (public half must be in server's `authorized_keys`) |

---

## Environment variables

| Variable | Service | Default | Notes |
|---|---|---|---|
| `SESSION_SECRET` | both | — | **Required in production.** Must be ≥ 32 characters and identical for both. |
| `CLAYDATE_API_URL` | app | `http://127.0.0.1:3001` | Where Next reaches the API. Also baked into the rewrites at build time. |
| `HTTPS` | app | unset | Set to `"true"` only if serving over HTTPS (enables secure cookies). |
| `DB_PATH` | api | `./data/claydate.db` | Path to the SQLite database file (same file and schema as before). |
| `DATA_DIR` | api | `./data/uploads` | Directory for uploaded photos. |
| `FRIEND_PASSCODE` / `GUEST_PASSCODE` | api | `sloslo` / `throw` | Shared login passwords. |
| `SANTA_ORGANIZERS` | api | empty | Comma-separated names allowed to run the Secret Santa draw. |
| `API_ADDR` | api | `127.0.0.1:3001` | Listen address (`0.0.0.0:3001` in the Docker image). |
| `API_THREADS` / `DB_READERS` | api | `2` / `4` | Async worker threads and SQLite reader connections. |

`DB_PATH` and `DATA_DIR` are created on startup. In production they live in the `claydata` Docker volume mounted at `/app/data` on the `api` container.
