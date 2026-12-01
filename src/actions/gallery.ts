"use server";

import { revalidatePath } from "next/cache";
import { getCurrentUser, canEdit } from "@/lib/session";
import { apiSend } from "@/lib/api";

/**
 * Delete a gallery photo. The API only deletes it for its owner, removes the
 * row first and then the file, and treats an already-missing file as fine.
 */
export async function deletePhotoAction(photoId: string): Promise<void> {
  const user = await getCurrentUser();
  if (!user || !canEdit(user.role)) return;

  const res = await apiSend<{ deleted: boolean; meetup_id?: string }>("DELETE", `/photos/${encodeURIComponent(photoId)}`);
  if (res.ok && res.data.meetup_id) {
    revalidatePath(`/meetups/${res.data.meetup_id}/gallery`);
  }
}
