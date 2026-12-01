"use server";

import { redirect } from "next/navigation";
import { getSession } from "@/lib/session";
import { apiSend } from "@/lib/api";
import {
  AVATAR_SHAPES,
  AVATAR_GLAZES,
  AVATAR_PATTERNS,
  DEFAULT_AVATAR,
  parseShape,
  encodeThrownShape,
  encodeThrown2Shape,
} from "@/lib/avatars";
import type { AvatarShape, AvatarGlaze, AvatarPattern } from "@/lib/avatars";

function validShape(id: string): AvatarShape {
  // Accept preset IDs directly
  if (AVATAR_SHAPES.some((s) => s.id === id)) {
    return id as AvatarShape;
  }
  // Accept thrown encodings: parse, clamp, re-encode canonically
  if (id.startsWith("thrown:")) {
    const parsed = parseShape(id);
    if (parsed.kind === "thrown") {
      // Re-encode with clamped values to sanitize client input
      return encodeThrownShape(parsed.params, parsed.face) as AvatarShape;
    }
  }
  // Accept thrown2 encodings: parse, clamp, re-encode canonically
  if (id.startsWith("thrown2:")) {
    const parsed = parseShape(id);
    if (parsed.kind === "thrown2") {
      return encodeThrown2Shape(parsed.h, parsed.widths, parsed.face, parsed.edge, parsed.faceT) as AvatarShape;
    }
  }
  return DEFAULT_AVATAR.shape;
}

function validGlaze(id: string): AvatarGlaze {
  if (AVATAR_GLAZES.some((g) => g.id === id)) return id as AvatarGlaze;
  // Raw hex glazes render via resolveGlaze — keep them instead of resetting
  if (/^#[0-9A-Fa-f]{3}$/.test(id) || /^#[0-9A-Fa-f]{6}$/.test(id)) {
    return id as AvatarGlaze;
  }
  return DEFAULT_AVATAR.glaze;
}

function validPattern(id: string): AvatarPattern {
  return AVATAR_PATTERNS.some((p) => p.id === id)
    ? (id as AvatarPattern)
    : DEFAULT_AVATAR.pattern;
}

// Only allow internal paths as post-login destinations (no open redirects)
function safeNext(raw: string): string {
  return raw.startsWith("/") && !raw.startsWith("//") ? raw : "/calendar";
}

export async function loginAction(formData: FormData): Promise<void> {
  const nextPath = safeNext((formData.get("next") ?? "").toString());

  // The API checks the passcode before it touches the DB, then validates the
  // name and creates (or updates) the user. Avatars are sanitized here because
  // lib/avatars.ts owns that grammar.
  const res = await apiSend<{ user_id: string; user_name: string; role: "friend" | "guest" }>("POST", "/login", {
    name: (formData.get("name") ?? "").toString(),
    passcode: (formData.get("passcode") ?? "").toString(),
    avatar_shape: validShape((formData.get("avatarShape") ?? "").toString()),
    avatar_glaze: validGlaze((formData.get("avatarGlaze") ?? "").toString()),
    avatar_pattern: validPattern((formData.get("avatarPattern") ?? "").toString()),
  });
  if (!res.ok) {
    // Keep ?next so a typo'd password doesn't lose where they were headed
    const params = new URLSearchParams({ error: res.error });
    if (formData.get("next")) params.set("next", nextPath);
    redirect(`/login?${params}`);
  }

  const session = await getSession();
  session.userId = res.data.user_id;
  session.userName = res.data.user_name;
  session.role = res.data.role;
  session.santaKey = undefined;
  await session.save();

  redirect(nextPath);
}

export async function logoutAction(): Promise<void> {
  const session = await getSession();
  // destroy() is synchronous; the cleared cookie goes out on the redirect response
  session.destroy();
  redirect("/login");
}
