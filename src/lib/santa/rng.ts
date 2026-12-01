// Reference implementation: the live code is the Rust port in server/src/santa.rs.
// server/tests/gen-fixtures.mjs runs this file to produce the parity vectors
// that `cargo test` checks, so keep the two in step.
import { randomInt } from "node:crypto";

/** Small seeded PRNG (mulberry32). Deterministic for tests; good enough for a family draw. */
export function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Cryptographically random seed for real draws. */
export function randomSeed(): number {
  return randomInt(0, 2 ** 31 - 1);
}

/** Fisher–Yates on a copy; never mutates the input. */
export function shuffle<T>(items: readonly T[], rng: () => number): T[] {
  const out = [...items];
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(rng() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}
