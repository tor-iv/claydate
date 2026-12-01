"use server";

import { revalidatePath } from "next/cache";
import { redirect } from "next/navigation";
import { getCurrentUser, canEdit } from "@/lib/session";
import { apiSend } from "@/lib/api";

const VALID_STATUSES = ["yes", "no", "maybe"] as const;
type RsvpStatus = (typeof VALID_STATUSES)[number];

export async function upsertRsvpAction(meetupId: string, status: RsvpStatus): Promise<void> {
  const user = await getCurrentUser();
  if (!user) redirect("/login");
  if (!canEdit(user.role)) return;
  if (!VALID_STATUSES.includes(status)) return;

  const res = await apiSend("PUT", `/meetups/${encodeURIComponent(meetupId)}/rsvp`, { status });
  if (!res.ok && res.status === 401) redirect("/login");

  revalidatePath(`/meetups/${meetupId}`);
  revalidatePath("/calendar");
}
