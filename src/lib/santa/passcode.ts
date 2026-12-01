// Reference implementation: the live code is the Rust port in server/src/santa.rs,
// which reads and writes the same "saltHex:hashHex" scrypt format and the same
// lockout policy. Keep the two in step.
import { randomBytes, scrypt, timingSafeEqual } from "node:crypto";

const PASSCODE_RE = /^\d{4,6}$/;
const KEY_LEN = 32;

export function isValidPasscode(code: string): boolean {
  return PASSCODE_RE.test(code);
}

function scryptAsync(code: string, salt: Buffer): Promise<Buffer> {
  return new Promise((resolve, reject) =>
    scrypt(code, salt, KEY_LEN, (err, key) => (err ? reject(err) : resolve(key))),
  );
}

/** Returns "saltHex:hashHex". */
export async function hashPasscode(code: string): Promise<string> {
  const salt = randomBytes(16);
  const key = await scryptAsync(code, salt);
  return `${salt.toString("hex")}:${key.toString("hex")}`;
}

export async function verifyPasscode(code: string, stored: string): Promise<boolean> {
  const [saltHex, hashHex] = stored.split(":");
  if (!saltHex || !hashHex) return false;
  const expected = Buffer.from(hashHex, "hex");
  if (expected.length !== KEY_LEN) return false;
  const actual = await scryptAsync(code, Buffer.from(saltHex, "hex"));
  return timingSafeEqual(actual, expected);
}

// ── Lockout policy ──────────────────────────────────────────────────────────
// In-memory per participant. One Node process serves the whole family, so a
// Map is enough; a restart clears it, which is acceptable for this scale.

export const LOCKOUT = { maxAttempts: 5, lockMs: 5 * 60 * 1000 };

type Attempts = { count: number; lockedUntil: number };
const attempts = new Map<string, Attempts>();

/**
 * Lockout policy. Callers run `isLocked(id)` first, then
 * `registerFailedAttempt(id)` for EVERY attempt before verifying (so a burst of
 * parallel guesses is counted before any finishes), then `clearAttempts(id)` on
 * success. The organizer's PIN reset also clears.
 *
 * Choices: the lock runs LOCKOUT.lockMs from the Nth failure and does not
 * extend while locked; once it expires the counter starts over. Tracking is per
 * participant (siblings guessing your PIN is the threat model here).
 */
export function registerFailedAttempt(id: string, now: number = Date.now()): void {
  const cur = attempts.get(id);
  if (cur && cur.lockedUntil > now) return; // already locked — don't extend
  const count = cur && cur.lockedUntil === 0 ? cur.count + 1 : 1;
  attempts.set(id, {
    count: count >= LOCKOUT.maxAttempts ? 0 : count,
    lockedUntil: count >= LOCKOUT.maxAttempts ? now + LOCKOUT.lockMs : 0,
  });
}

export function isLocked(id: string, now: number = Date.now()): boolean {
  const cur = attempts.get(id);
  if (!cur || cur.lockedUntil === 0) return false;
  if (cur.lockedUntil > now) return true;
  attempts.delete(id); // lock expired — start fresh
  return false;
}

export function clearAttempts(id: string): void {
  attempts.delete(id);
}
