# ClayDate for agents

The app is one Rust binary in `server/` (axum + maud + SQLite). There is no
Next.js anymore: pages are rendered in `server/src/web/`.

- Run: `pnpm dev` (cargo run). Test: `pnpm test` (vitest + cargo test).
- Browser assets in `server/assets/` are prebuilt and committed. After editing
  `src/client/*`, `src/components/avatar/*`, or Tailwind classes in
  `server/src/web/*.rs`, run `pnpm build:assets` and commit the output (CI
  checks they are up to date).
- `src/lib/*.ts` is reference code for the parity fixtures (`pnpm fixtures`).
- Merging to `main` deploys to production (fieldhouse `claydate` service).
