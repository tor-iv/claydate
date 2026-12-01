/**
 * Server-side client for the Rust API (server/). Every DB read and write goes
 * through here: the Next server forwards the visitor's session cookie, and the
 * internal key proves the call came from this server rather than a browser.
 */
import { createHmac } from "node:crypto";
import { cookies } from "next/headers";
import { redirect } from "next/navigation";
import { resolveSecret } from "./session";

const API_URL = (process.env.CLAYDATE_API_URL ?? "http://127.0.0.1:3001").replace(/\/$/, "");
const COOKIE = "claydate-session";

let internalKey: string | undefined;
function key(): string {
  // Same derivation as derive_internal_key in server/src/main.rs
  internalKey ??= createHmac("sha256", resolveSecret()).update("claydate-internal-api").digest("hex");
  return internalKey;
}

export type ApiResult<T> = { ok: true; data: T } | { ok: false; status: number; error: string };

async function call<T>(method: string, path: string, body?: unknown): Promise<ApiResult<T>> {
  const session = (await cookies()).get(COOKIE)?.value;
  const res = await fetch(`${API_URL}/internal${path}`, {
    method,
    headers: {
      "x-claydate-internal": key(),
      ...(session ? { cookie: `${COOKIE}=${session}` } : {}),
      ...(body !== undefined ? { "content-type": "application/json" } : {}),
    },
    body: body !== undefined ? JSON.stringify(body) : undefined,
    cache: "no-store",
  });
  if (res.status === 204) return { ok: true, data: undefined as T };
  const json = await res.json().catch(() => ({}));
  if (!res.ok) {
    if (res.status >= 500) throw new Error(`claydate-api ${method} ${path} → ${res.status}`);
    return { ok: false, status: res.status, error: (json as { error?: string }).error ?? res.statusText };
  }
  return { ok: true, data: json as T };
}

/**
 * GET that a page needs to render. Signed-out (or stale-cookie) visitors go
 * to login; a missing record returns null so the page can call notFound().
 */
export async function apiGet<T>(path: string, loginNext?: string): Promise<T | null> {
  const r = await call<T>("GET", path);
  if (r.ok) return r.data;
  if (r.status === 401) redirect(loginNext ? `/login?next=${encodeURIComponent(loginNext)}` : "/login");
  if (r.status === 403) return null;
  if (r.status === 404) return null;
  throw new Error(`claydate-api GET ${path} → ${r.status} ${r.error}`);
}

export function apiSend<T = unknown>(method: "POST" | "PUT" | "DELETE", path: string, body?: unknown): Promise<ApiResult<T>> {
  return call<T>(method, path, body ?? {});
}

/** Plain-JSON copy of a submitted form (string fields only). */
export function formToObject(fd: FormData): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of fd.entries()) if (typeof v === "string" && !k.startsWith("$ACTION")) out[k] = v;
  return out;
}

// ── Shared row shapes returned by the API ───────────────────────────────────

export interface ApiUser {
  id: string;
  name: string;
  avatar_shape: string;
  avatar_glaze: string;
  avatar_pattern: string;
}

export function userInfo(u: ApiUser) {
  return { name: u.name, avatarShape: u.avatar_shape, avatarGlaze: u.avatar_glaze, avatarPattern: u.avatar_pattern };
}
