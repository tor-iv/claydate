// Builds the browser assets the Rust server embeds (server/assets/):
//   app.css  — Tailwind over the Rust templates + the login island
//   app.js   — small vanilla script used on every page
//   login.js — the avatar builder (React), login page only
// Run from the repo root: pnpm build:assets. The output is committed so the
// server image builds without Node.
import { build } from "esbuild";
import { execFileSync } from "node:child_process";
import { statSync } from "node:fs";

const root = new URL("..", import.meta.url).pathname;
const out = `${root}server/assets`;
const common = {
  bundle: true, minify: true, format: "iife", target: ["es2020", "safari15"], logLevel: "warning",
  alias: { "@": `${root}src` }, define: { "process.env.NODE_ENV": '"production"' }, legalComments: "none",
};
await build({ ...common, entryPoints: [`${root}src/client/app.ts`], outfile: `${out}/app.js` });
await build({ ...common, entryPoints: [`${root}src/client/login.tsx`], outfile: `${out}/login.js`, jsx: "automatic" });
execFileSync(`${root}node_modules/.bin/tailwindcss`, ["-i", `${root}src/client/app.css`, "-o", `${out}/app.css`, "--minify"], { stdio: "inherit", cwd: root });
for (const f of ["app.css", "app.js", "login.js"]) console.log(`${f.padEnd(9)} ${(statSync(`${out}/${f}`).size / 1024).toFixed(1)} KB`);
