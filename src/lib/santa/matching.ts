// Reference implementation: the live code is the Rust port in server/src/santa.rs.
// server/tests/gen-fixtures.mjs runs this file to produce the parity vectors
// that `cargo test` checks, so keep the two in step.
import { shuffle } from "./rng";

export type MatchInput = {
  /** Participant ids. */
  participants: string[];
  /** Symmetric pairs who must not draw each other (either direction). */
  exclusions: [string, string][];
  /** When true, produce one big gift chain (single cycle) so no A↔B swaps exist. */
  noMutualPairs: boolean;
  /** Random source in [0, 1). Seeded in tests, crypto-seeded for real draws. */
  rng: () => number;
  /** Backtracking budget; defaults to 1e6 node visits. */
  maxSteps?: number;
};

export type MatchResult =
  | { ok: true; pairs: [giver: string, receiver: string][] }
  | { ok: false; reason: string; blockedId?: string };

const DEFAULT_MAX_STEPS = 1_000_000;

/** Map each participant to the set of people they are allowed to draw. */
export function buildAllowed(
  participants: string[],
  exclusions: [string, string][],
): Map<string, Set<string>> {
  const allowed = new Map<string, Set<string>>();
  for (const p of participants) {
    allowed.set(p, new Set(participants.filter((q) => q !== p)));
  }
  for (const [a, b] of exclusions) {
    allowed.get(a)?.delete(b);
    allowed.get(b)?.delete(a);
  }
  return allowed;
}

export function match(input: MatchInput): MatchResult {
  const { participants, exclusions, noMutualPairs, rng } = input;
  const n = participants.length;

  const minPeople = noMutualPairs ? 3 : 2;
  if (n < minPeople) {
    return {
      ok: false,
      reason: noMutualPairs
        ? "one big gift chain needs at least 3 people"
        : "need at least 2 people to draw",
    };
  }

  const allowed = buildAllowed(participants, exclusions);
  for (const p of participants) {
    if (allowed.get(p)!.size === 0) {
      return { ok: false, reason: `${p} has no one they can draw`, blockedId: p };
    }
  }

  const budget = { steps: input.maxSteps ?? DEFAULT_MAX_STEPS };
  const chosen = noMutualPairs
    ? search(
        n,
        // slot 0 is fixed to participants[0]; each later slot must be drawable by the previous one
        (i, path) => (i === 0 ? [participants[0]] : [...allowed.get(path[i - 1])!]),
        // the chain must close: last person can give to the first
        (path) => allowed.get(path[n - 1])!.has(path[0]),
        rng,
        budget,
      )
    : search(
        n,
        // slot i is the receiver for participants[i]
        (i) => [...allowed.get(participants[i])!],
        () => true,
        rng,
        budget,
      );

  if (!chosen) {
    return {
      ok: false,
      reason:
        budget.steps <= 0
          ? "couldn't find a valid arrangement in time — loosen the exclusions"
          : "no valid arrangement exists with these exclusions — loosen them",
    };
  }

  const pairs: [string, string][] = noMutualPairs
    ? chosen.map((giver, i) => [giver, chosen[(i + 1) % n]])
    : participants.map((giver, i) => [giver, chosen[i]]);
  return { ok: true, pairs };
}

/**
 * Randomized backtracking search.
 *
 * Fills `slots` positions in order. `candidatesFor(i, chosen)` lists every id
 * that could legally go in slot `i` given slots 0..i-1; ids already used are
 * skipped so each person appears exactly once. `acceptFinal` gets the last word
 * on a full assignment (cycle mode checks the chain closes).
 *
 * Candidates are shuffled with the seeded rng so every draw differs but the
 * same seed replays. Each placement costs one `budget.steps`; once it hits 0
 * every level unwinds with null so a nasty exclusion graph can never hang a
 * Server Action, and `match()` words that as "in time" rather than
 * "impossible". Backtracking (vs. rejection sampling) is what lets us tell
 * those two apart.
 */
function search(
  slots: number,
  candidatesFor: (i: number, chosen: string[]) => string[],
  acceptFinal: (chosen: string[]) => boolean,
  rng: () => number,
  budget: { steps: number },
): string[] | null {
  const chosen: string[] = [];
  const used = new Set<string>();

  const fill = (i: number): boolean => {
    if (i === slots) return acceptFinal(chosen);
    for (const c of shuffle(candidatesFor(i, chosen), rng)) {
      if (used.has(c)) continue;
      if (budget.steps <= 0) return false;
      budget.steps--;
      chosen.push(c);
      used.add(c);
      if (fill(i + 1)) return true;
      chosen.pop();
      used.delete(c);
      if (budget.steps <= 0) return false;
    }
    return false;
  };

  return fill(0) ? chosen : null;
}
