"use server";

import { redirect } from "next/navigation";
import { getSession } from "@/lib/session";
import { apiSend, formToObject } from "@/lib/api";

// Every rule (who may join, PIN checks and lockout, draw state, organizer
// rights) is enforced by the Rust API; these actions forward the form and turn
// the answer into the same ?error= / ?notice= redirects as before.

type Page = "/santa" | "/santa/me" | "/santa/organize";
type Answer = { notice?: string; santa_key?: string };

function go(path: Page, error?: string, notice?: string): never {
  const params = new URLSearchParams();
  if (error) params.set("error", error);
  if (notice) params.set("notice", notice);
  redirect(params.size ? `${path}?${params}` : path);
}

async function run(name: string, page: Page, formData?: FormData): Promise<Answer> {
  const res = await apiSend<Answer>("POST", `/santa/action/${name}`, formData ? formToObject(formData) : {});
  if (res.ok) return res.data;
  if (res.status === 401) redirect("/login?next=/santa");
  if (res.status === 403) redirect("/santa");
  go(page, res.error);
}

/** Simple actions: forward, then land back on `page` with the API's notice. */
async function simple(name: string, page: Page, formData?: unknown): Promise<void> {
  const out = await run(name, page, formData instanceof FormData ? formData : undefined);
  go(page, undefined, out.notice);
}

// ── Joining ─────────────────────────────────────────────────────────────────
export async function joinSantaAction(formData?: FormData): Promise<void> {
  await simple("join", "/santa", formData);
}
export async function leaveSantaAction(formData?: FormData): Promise<void> {
  await simple("leave", "/santa", formData);
}

// ── Reveal PIN ──────────────────────────────────────────────────────────────
// ClayDate's login is a shared password, so anyone can log in as anyone. The
// PIN is what keeps *your* match yours; the session remembers it was entered.

async function unlockWith(name: "set-pin" | "unlock", formData: FormData): Promise<void> {
  const out = await run(name, "/santa", formData);
  const session = await getSession();
  session.santaKey = out.santa_key;
  await session.save();
  go("/santa");
}

export async function setRevealPinAction(formData: FormData): Promise<void> {
  await unlockWith("set-pin", formData);
}

export async function unlockRevealAction(formData: FormData): Promise<void> {
  await unlockWith("unlock", formData);
}

export async function hideRevealAction(): Promise<void> {
  const session = await getSession();
  session.santaKey = undefined;
  await session.save();
  go("/santa");
}

// ── Wish list ───────────────────────────────────────────────────────────────
export async function addWishItemAction(formData?: FormData): Promise<void> {
  await simple("wish-add", "/santa/me", formData);
}
export async function removeWishItemAction(formData?: FormData): Promise<void> {
  await simple("wish-remove", "/santa/me", formData);
}
export async function moveWishItemAction(formData?: FormData): Promise<void> {
  await simple("wish-move", "/santa/me", formData);
}

// ── Organizer ───────────────────────────────────────────────────────────────
export async function saveSettingsAction(formData?: FormData): Promise<void> {
  await simple("settings", "/santa/organize", formData);
}
export async function addParticipantAction(formData?: FormData): Promise<void> {
  await simple("participant-add", "/santa/organize", formData);
}
export async function removeParticipantAction(formData?: FormData): Promise<void> {
  await simple("participant-remove", "/santa/organize", formData);
}
export async function resetPinAction(formData?: FormData): Promise<void> {
  await simple("pin-reset", "/santa/organize", formData);
}
export async function addExclusionAction(formData?: FormData): Promise<void> {
  await simple("exclusion-add", "/santa/organize", formData);
}
export async function removeExclusionAction(formData?: FormData): Promise<void> {
  await simple("exclusion-remove", "/santa/organize", formData);
}
export async function checkDrawAction(formData?: FormData): Promise<void> {
  await simple("check", "/santa/organize", formData);
}
export async function runDrawAction(formData?: FormData): Promise<void> {
  await simple("draw", "/santa/organize", formData);
}
export async function redrawAction(formData?: FormData): Promise<void> {
  await simple("redraw", "/santa/organize", formData);
}
export async function unsealAction(formData?: FormData): Promise<void> {
  await simple("unseal", "/santa/organize", formData);
}
