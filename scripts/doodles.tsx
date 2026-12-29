// Bundled by scripts/gen-doodles.mjs: renders every DoodleIcon with a
// placeholder colour so the Rust server can reuse the exact markup.
import { renderToStaticMarkup } from "react-dom/server";
import DoodleIcon, { type DoodleName } from "@/components/ui/DoodleIcon";

export const NAMES: DoodleName[] = [
  "pot", "star", "squiggle", "flame", "leaf", "sparkle", "crystal", "amphora", "secret", "calendar", "camera", "pin",
  "teacup", "chat", "wave", "cloud", "apple", "party", "eyes", "music", "pen", "palette", "sprout", "moon", "swirl",
  "sun", "ocean", "blossom", "stone", "kite",
];

export function inner(name: DoodleName): string {
  const html = renderToStaticMarkup(<DoodleIcon name={name} size={20} color="__COLOR__" />);
  const open = html.indexOf(">") + 1;
  return html.slice(open, html.lastIndexOf("</svg>"));
}
export const wrapper = renderToStaticMarkup(<DoodleIcon name="pot" size={20} color="__COLOR__" />);
