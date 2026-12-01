"use server";

import { redirect } from "next/navigation";
import { revalidatePath } from "next/cache";
import { getCurrentUser, canEdit } from "@/lib/session";
import { apiSend, formToObject } from "@/lib/api";

export async function createMeetupAction(formData: FormData): Promise<void> {
  const user = await getCurrentUser();
  if (!user) redirect("/login");
  if (!canEdit(user.role)) redirect("/calendar");

  // The API validates title/date/time/location/note and answers with the
  // same friendly messages the form shows back via ?error=
  const res = await apiSend<{ id: string }>("POST", "/meetups", formToObject(formData));
  if (!res.ok) {
    if (res.status === 401) redirect("/login");
    if (res.status === 403) redirect("/calendar");
    redirect("/meetups/new?error=" + encodeURIComponent(res.error));
  }

  revalidatePath("/calendar");
  redirect(`/meetups/${res.data.id}`);
}
