// Bundled by scripts/gen-fixtures.mjs: renders avatars with the real React
// components so server/src/web/avatar.rs can be checked against them.
import { renderToStaticMarkup } from "react-dom/server";
import VaseAvatar from "@/components/avatar/VaseAvatar";
import {
  AVATAR_SHAPES, AVATAR_GLAZES, AVATAR_PATTERNS, DEFAULT_AVATAR,
  parseShape, encodeThrownShape, encodeThrown2Shape, encodeMiiFace,
} from "@/lib/avatars";
import type { AvatarShape, AvatarGlaze, AvatarPattern } from "@/lib/avatars";

// The login sanitizers, verbatim from the old src/actions/auth.ts.
function validShape(id: string): AvatarShape {
  if (AVATAR_SHAPES.some((s) => s.id === id)) return id as AvatarShape;
  if (id.startsWith("thrown:")) {
    const parsed = parseShape(id);
    if (parsed.kind === "thrown") return encodeThrownShape(parsed.params, parsed.face) as AvatarShape;
  }
  if (id.startsWith("thrown2:")) {
    const parsed = parseShape(id);
    if (parsed.kind === "thrown2") return encodeThrown2Shape(parsed.h, parsed.widths, parsed.face, parsed.edge, parsed.faceT) as AvatarShape;
  }
  return DEFAULT_AVATAR.shape;
}
function validGlaze(id: string): AvatarGlaze {
  if (AVATAR_GLAZES.some((g) => g.id === id)) return id as AvatarGlaze;
  if (/^#[0-9A-Fa-f]{3}$/.test(id) || /^#[0-9A-Fa-f]{6}$/.test(id)) return id as AvatarGlaze;
  return DEFAULT_AVATAR.glaze;
}
function validPattern(id: string): AvatarPattern {
  return AVATAR_PATTERNS.some((p) => p.id === id) ? (id as AvatarPattern) : DEFAULT_AVATAR.pattern;
}

// mulberry32, so the case list is stable between runs
function rng(seed: number) {
  return () => {
    seed |= 0; seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const r = rng(20261229);
const pick = <T,>(a: readonly T[]) => a[Math.floor(r() * a.length)];
const n = (lo: number, hi: number) => lo + r() * (hi - lo);

const faces = ["none", "happy", "sleepy", "winky", "surprised"];
function randomMii() {
  return encodeMiiFace({
    eyes: Math.floor(r() * 6), brows: Math.floor(r() * 5), mouth: Math.floor(r() * 6), cheeks: Math.floor(r() * 4),
    accessory: pick(["none", "glasses", "sunglasses", "mustache", "star"]), ink: pick(["#2C1810", "#1F4E8C", "#B85C2A"]),
  });
}
function randomDraw() {
  const strokes: string[] = [];
  const count = 1 + Math.floor(r() * 4);
  for (let s = 0; s < count; s++) {
    const pts: number[] = [];
    const len = 2 + Math.floor(r() * 10);
    for (let i = 0; i < len; i++) pts.push(Math.round(n(0, 100)), Math.round(n(0, 100)));
    const prefix = r() < 0.5 ? "" : `${r() < 0.5 ? "c#" + Math.floor(r() * 0xffffff).toString(16).padStart(6, "0") + "~" : ""}${r() < 0.5 ? "w" + (1 + Math.floor(r() * 9)) + "~" : ""}`;
    strokes.push(prefix + pts.join(","));
  }
  return "draw:" + strokes.join("|");
}

const shapes: string[] = [
  ...AVATAR_SHAPES.map((s) => s.id), "", "nonsense", "thrown:", "thrown:h=0.5", "thrown2:h=0.5;w=0.5",
  "thrown:h=1.2,b=-1,n=abc,l=0.5,f=0.5;face=happy", "thrown:h=0.5,b=0.5,n=0.5,l=0.5,f=0.5;face=bogus",
  "thrown2:h=0.6;w=0.4,0.72,0.5;face=happy", "thrown2:h=0.2;w=0.9,0.1,0.9,0.1,0.9,0.1;face=winky;edge=0.7",
  "thrown2:h=0.9;w=1;face=happy", "thrown2:h=0.9;w=0.5,0.5,0.5,0.5,0.5,0.5,0.5;face=happy",
  "thrown2:h=1;w=0.3,0.6;face=draw:;fs=9;fx=-99;fy=99;fa=1", "thrown2:h=0.5;w=0.5,0.5,0.5;face=draw:1,2,3|5,5,5,5,5,5",
  "thrown2:h=0.5;w=0.5,0.5,0.5;face=draw:c#zzzzzz~1,2,3,4|w0~1,2,3,4|c#123456;w5;10,20,30,40", "thrown2:h=0.5;w=0.5,0.5,0.5;face=draw:,,1,2,0x10,1e1,Infinity",
  "thrown2:h=0.5;w=0.5,0.5,0.5;face=mii:e9~b-3~mx~c2~aunknown~izzzzzz", "thrown2:h=0.5;w=0.5,0.5,0.5;face=mii:",
  "thrown2:h=0.40;w=0.2,0.8,0.3;edge=straight;face=surprised;fa=0.0005", "thrown2: h = 0.7 ; w = 0.4 , 0.6 , 0.5 ; face = sleepy ",
  "thrown2:h=0.333;w=0.125,0.375,0.625;face=happy;fs=1.125;fx=0.125;fy=-0.125;fa=0.0125",
];
for (let i = 0; i < 70; i++) {
  shapes.push(encodeThrownShape({ h: r(), b: r(), n: r(), l: r(), f: r() }, pick(faces) as never));
}
for (let i = 0; i < 160; i++) {
  const h = r();
  const bands = 2 + Math.round(h * 2);
  const widths = Array.from({ length: r() < 0.2 ? 2 + Math.floor(r() * 5) : bands }, () => r());
  const face = pick(["happy", "sleepy", "winky", "surprised", "none", "mii", "mii", "draw", "draw"]);
  const faceStr = face === "mii" ? randomMii() : face === "draw" ? randomDraw() : face;
  const faceT = r() < 0.5 ? undefined : { s: n(0.4, 2), x: n(-15, 15), y: n(-15, 15), a: n(-0.5, 0.5) };
  shapes.push(encodeThrown2Shape(h, widths, faceStr, r() < 0.5 ? 0 : r(), faceT));
}
const glazes = [...AVATAR_GLAZES.map((g) => g.id), "#3a7", "#C47A3A", "", "unknown"];
const patterns = [...AVATAR_PATTERNS.map((p) => p.id), "", "zigzag"];
const sizes = [22, 32, 39, 40, 64, 96];

const cases: unknown[] = [];
shapes.forEach((shape, i) => {
  const glaze = glazes[i % glazes.length];
  const pattern = patterns[(i * 7) % patterns.length];
  const size = sizes[(i * 5) % sizes.length];
  const cls = i % 4 === 0 ? "flex-shrink-0 mt-0.5" : undefined;
  cases.push({ shape, glaze, pattern, size, class: cls ?? null, html: renderToStaticMarkup(<VaseAvatar shape={shape} glaze={glaze} pattern={pattern} size={size} className={cls} />) });
});

const sanitize: unknown[] = [];
for (const s of shapes) sanitize.push({ kind: "shape", in: s, out: validShape(s) });
for (const g of [...glazes, "#12345", "#GGGGGG", "#abcdef"]) sanitize.push({ kind: "glaze", in: g, out: validGlaze(g) });
for (const p of patterns) sanitize.push({ kind: "pattern", in: p, out: validPattern(p) });

export const avatarCases = cases;
export const sanitizeCases = sanitize;
