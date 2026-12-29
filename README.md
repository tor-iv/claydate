# ClayDate

A pottery meetup calendar for the friends of Slo Slo Studio. Create meetups, RSVP, leave comments, and share photos from the kiln room.

The whole app is **one Rust binary** (axum + SQLite via rusqlite, pages rendered on the server with maud). It renders every page, handles the forms, resizes uploaded photos, serves the calendar feeds and runs Secret Santa (draw, PINs, lockout). No Node at runtime: it idles at a few MB of RAM.

The browser gets plain HTML forms plus two small prebuilt scripts in `server/assets/`:

- `app.js` (a few KB): double-submit guard, photo uploader, tap-to-create on the week grid.
- `login.js`: the avatar builder (React), loaded on the login page only.

They are compiled into the binary and committed, so building the server needs no Node.

---

## Local dev

Needs a Rust toolchain (`rustup`). Node 22+ and pnpm are only needed to rebuild the browser assets or run the TS tests.

```bash
pnpm dev            # http://127.0.0.1:3000 (cargo run)
pnpm seed           # optional: sample meetups and users
pnpm test           # vitest + cargo test
pnpm build:assets   # after editing src/client/*, src/components/avatar/* or Tailwind classes in server/src/web/*
```

Code layout:

- `server/src/web/`: pages (`pages.rs`, `santa_pages.rs`), layout and shared bits (`ui.rs`), avatar SVGs (`avatar.rs`), New York dates (`dates.rs`), the auth/CSRF gate (`mod.rs`).
- `server/src/meetups.rs`, `santa_api.rs`: data rules and queries. `public.rs`: uploads, photos, feeds.
- `src/client/`: the browser scripts and the Tailwind entry (`app.css`). `src/components/avatar/`: the React avatar builder.
- The TS in `src/lib/` is the old reference code. `pnpm fixtures` regenerates the fixtures that check the Rust ports (sessions, matching, calendar feeds, avatar markup) against it.

---

## Deploy

ClayDate runs as one container behind Caddy on the fieldhouse Hetzner box (see `server/DEPLOY.md`). Pushing to `main` runs `.github/workflows/deploy.yml`, which rebuilds and restarts the `claydate` service.

For a standalone box, this repo's `docker-compose.yml` runs the app and Caddy:

```bash
git clone <repo> /opt/claydate && cd /opt/claydate
echo "SESSION_SECRET=$(openssl rand -hex 32)" > .env   # keep this safe
docker compose --env-file .env up -d --build
```

---

## Environment variables

| Variable | Default | Notes |
|---|---|---|
| `SESSION_SECRET` | — | **Required in production.** At least 32 characters. Keep the old value to keep everyone signed in. |
| `HTTPS` | unset | `"true"` when served over HTTPS (secure cookies). |
| `DB_PATH` | `./data/claydate.db` | SQLite database file. |
| `DATA_DIR` | `./data/uploads` | Uploaded photos. |
| `FRIEND_PASSCODE` / `GUEST_PASSCODE` | `sloslo` / `throw` | Shared login passwords. |
| `SANTA_ORGANIZERS` | empty | Comma-separated names allowed to run the Secret Santa draw. |
| `ADDR` (or `PORT`) | `127.0.0.1:3000` | Listen address. The Docker image uses `0.0.0.0:3000`. |
| `API_THREADS` / `DB_READERS` | `2` / `4` | Async worker threads and SQLite reader connections. |

`DB_PATH` and `DATA_DIR` are created on startup. In production they live in the `claydata` volume mounted at `/app/data`.
