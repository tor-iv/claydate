// Regenerates the cross-language fixtures the Rust unit tests check against.
// Run from the repo root: node server/tests/gen-fixtures.mjs
import { sealData } from "iron-session";
import { scryptSync } from "node:crypto";
import { writeFileSync } from "node:fs";

const dir = new URL("./fixtures/", import.meta.url);
const PW = "test-secret-that-is-at-least-32-chars-long";

const seal = await sealData({ userId: "u1", userName: "Maya", role: "guest", santaKey: "abc" }, { password: PW, ttl: 0 });
writeFileSync(new URL("seal.txt", dir), seal + "\n");

// PIN hash in the app's "saltHex:hashHex" format (node scrypt defaults N=16384 r=8 p=1)
const salt = Buffer.from("00112233445566778899aabbccddeeff", "hex");
writeFileSync(new URL("pin.txt", dir), `${salt.toString("hex")}:${scryptSync("4321", salt, 32).toString("hex")}\n`);

// mulberry32 + Fisher-Yates vectors
function mulberry32(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const r = mulberry32(42);
writeFileSync(new URL("rng.json", dir), JSON.stringify(Array.from({ length: 5 }, () => r())) + "\n");

// Full draw vectors from the real TS implementation (node strips the types)
// matching.ts imports "./rng" without an extension, so copy both into a temp
// dir with the specifier fixed up (rng.ts only needs node:crypto).
import { mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
const tmp = mkdtempSync(`${tmpdir()}/claydate-fixtures-`);
const src = new URL("../../src/lib/santa/", import.meta.url);
writeFileSync(`${tmp}/rng.ts`, readFileSync(new URL("rng.ts", src)));
writeFileSync(`${tmp}/matching.ts`, readFileSync(new URL("matching.ts", src), "utf8").replace('from "./rng"', 'from "./rng.ts"'));
const { match } = await import(`${tmp}/matching.ts`);
const people = Array.from({ length: 7 }, (_, i) => `p${i}`);
const draws = [false, true].map((noMutualPairs) =>
  match({ participants: people, exclusions: [["p0", "p2"]], noMutualPairs, rng: mulberry32(123) }),
);
writeFileSync(new URL("draws.json", dir), JSON.stringify(draws) + "\n");

// ICS feed bytes for one tricky meetup (folding, escaping, midnight rollover)
const { buildFeed } = await import("../../src/lib/ics.ts");
const note = "line one\nline two, with; stuff — ".repeat(4);
writeFileSync(new URL("feed.ics", dir), buildFeed([{ id: "abc", title: "Wheel, night", location: "Slo Slo Studio", date: "2026-12-31", time: "23:30", note, created_at: 1764547200123 }]));

// Avatar markup from the real React components (server/src/web/avatar.rs)
import { build } from "esbuild";
const bundle = new URL("../../node_modules/.claydate-avatar-fixtures.mjs", import.meta.url).pathname; // inside the repo so react resolves
await build({
  entryPoints: [new URL("../../scripts/avatar-fixtures.tsx", import.meta.url).pathname],
  bundle: true, platform: "node", format: "esm", jsx: "automatic", outfile: bundle, logLevel: "warning",
  external: ["react", "react-dom", "react/*", "react-dom/*"], define: { "process.env.NODE_ENV": "\"production\"" },
  alias: { "@": new URL("../../src", import.meta.url).pathname },
});
const { avatarCases, sanitizeCases } = await import(bundle);
writeFileSync(new URL("avatars.json", dir), JSON.stringify(avatarCases) + "\n");
writeFileSync(new URL("avatar-sanitize.json", dir), JSON.stringify(sanitizeCases) + "\n");
console.log(`avatars: ${avatarCases.length} cases, sanitize: ${sanitizeCases.length}`);
