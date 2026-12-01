import { apiGet } from "@/lib/api";

/** The viewer's Secret Santa standing, as returned by every /santa/* API read. */
export interface SantaCtx {
  user: { id: string; name: string };
  role: "friend" | "guest";
  is_organizer: boolean;
  participant: { has_pin: boolean; joined_at: number } | null;
}

export interface SantaExchange {
  year: number;
  budget_text: string | null;
  deadline_date: string | null;
  house_rules: string | null;
  no_mutual_pairs: boolean;
  draw_status: "none" | "drawn" | "unsealed";
  drawn_at: number | null;
  unsealed_at: number | null;
}

export interface WishItem {
  id: string;
  title: string;
  url: string | null;
  price_note: string | null;
  position: number;
}

/**
 * Load a /santa page's data. Signed-out visitors go to login (and back to
 * /santa); non-organizers asking for organizer data are sent home by the
 * caller when this returns null.
 */
export function santaGet<T>(path: string): Promise<(T & { ctx: SantaCtx }) | null> {
  return apiGet<T & { ctx: SantaCtx }>(`/santa${path}`, "/santa");
}
