# Deploying on fieldhouse

Production runs the `claydate` service from `/opt/fieldhouse/docker-compose.yml`
(build context `../claydate`, port 3000, volume `claydata:/app/data`,
`env_file: ../claydate/.env`, `HTTPS: "true"`).

The Rust image is a drop-in for the old Next.js one, so **nothing on the box
changes**:

- same port (3000), same uid (1001), same volume path (`/app/data`);
- same env vars (`SESSION_SECRET`, `SANTA_ORGANIZERS`, `DB_PATH`, `DATA_DIR`,
  `HTTPS`, passcodes);
- same database file and schema, same session cookie format: everyone stays
  signed in;
- Caddy keeps `reverse_proxy claydate:3000`.

Merging to `main` deploys it: the workflow runs
`docker compose build claydate && docker compose up -d --force-recreate claydate`.
A cold build (no cached dependency layer) takes a few minutes on the box.

The image is `FROM scratch`: there is no shell, so `docker compose exec claydate sh`
won't work. Inspect the data from a throwaway container instead:

```sh
docker run --rm -it -v claydata:/v alpine sh   # then apk add sqlite
```

## Rollback

The schema is unchanged. Revert the merge on `main` (or `git checkout` the old
commit in `/opt/claydate`) and rebuild `claydate`. The old Next image reads the
same volume, and cookies issued by Rust unseal with iron-session (checked), so
nobody is signed out either way.
