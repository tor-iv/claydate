# Deploying the Rust API on fieldhouse

Production runs from `/opt/fieldhouse/docker-compose.yml`, not this repo's
compose file. Before this branch merges to `main` (which auto-deploys only the
`claydate` service), fieldhouse needs a second service and Caddy routes.

## 1. Compose: add `claydate-api`, move the volume to it

```yaml
  claydate-api:
    build:
      context: ../claydate
      dockerfile: server/Dockerfile
    env_file: ../claydate/.env        # SESSION_SECRET, SANTA_ORGANIZERS, passcodes
    expose: ["3001"]
    volumes:
      - claydatedata:/app/data        # same volume the Node app used: DB + uploads
    restart: unless-stopped

  claydate:
    # ...existing build/env_file...
    environment:
      CLAYDATE_API_URL: http://claydate-api:3001
    depends_on: [claydate-api]
    # the data volume is no longer needed here
```

Use whatever the existing claydate volume is actually called in fieldhouse
(the playbook pattern is `<app>data`). The API runs as uid 1001, the same as the
old Node image, so the existing files stay writable.

## 2. Caddy: send uploads, photos and feeds straight to Rust

Inside the existing `claydate.nyc` block (keep `import accesslog` and the rest):

```
	@claydate_api path /api/upload /api/feed/* /api/meetup-ics/* /uploads/*
	handle @claydate_api {
		reverse_proxy claydate-api:3001
	}
	handle {
		reverse_proxy claydate:3000
	}
```

The Caddyfile is a single-file bind mount: after editing, run
`docker compose restart caddy`, not `caddy reload`.

## 3. First deploy

```sh
cd /opt/claydate && git pull
cd /opt/fieldhouse
docker compose build claydate-api claydate
docker compose up -d --force-recreate claydate-api claydate
docker compose restart caddy
```

`.github/workflows/deploy.yml` on this branch already builds and recreates
both services. Until step 1 is done it fails at the build step, which leaves
the old containers running instead of shipping a UI with no API.

## Rollback

The database schema is unchanged, so going back to the old commit and
re-mounting the volume on `claydate` works as before.
