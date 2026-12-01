"use server";

import { revalidatePath } from "next/cache";
import { redirect } from "next/navigation";
import { getCurrentUser, canEdit } from "@/lib/session";
import { apiSend } from "@/lib/api";

export async function addCommentAction(meetupId: string, formData: FormData): Promise<void> {
  const user = await getCurrentUser();
  if (!user) redirect("/login");
  if (!canEdit(user.role)) return;

  const body = (formData.get("body") ?? "").toString().trim();
  // Silently ignore empty / too-long comments (the textarea caps at 500)
  if (!body || body.length > 500) return;

  const res = await apiSend("POST", `/meetups/${encodeURIComponent(meetupId)}/comments`, { body });
  if (!res.ok && res.status === 401) redirect("/login");
  revalidatePath(`/meetups/${meetupId}`);
}
