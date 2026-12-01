import { notFound } from "next/navigation";
import { apiGet, userInfo, type ApiUser } from "@/lib/api";
import { getCurrentUser, canEdit as canEditFn } from "@/lib/session";
import WobblyCard from "@/components/ui/WobblyCard";
import DoodleIcon from "@/components/ui/DoodleIcon";
import PhotoUploader from "@/components/gallery/PhotoUploader";
import GalleryGrid from "@/components/gallery/GalleryGrid";
import DeletePhotoButton from "@/components/gallery/DeletePhotoButton";
import type { GalleryPhotoEntry } from "@/components/gallery/GalleryGrid";

interface GalleryPageProps {
  params: Promise<{ id: string }>;
}

export default async function GalleryPage({ params }: GalleryPageProps) {
  const { id } = await params;

  // Meetup title + photos (newest first) with their uploaders
  const data = await apiGet<{
    meetup: { id: string; title: string };
    photos: { id: string; filename: string; caption: string | null; created_at: number; user: ApiUser }[];
  }>(`/meetups/${encodeURIComponent(id)}/photos`, `/meetups/${id}/gallery`);

  if (!data) {
    notFound();
  }

  const { meetup } = data;
  const photos: GalleryPhotoEntry[] = data.photos.map((p) => ({
    filename: p.filename,
    caption: p.caption,
    created_at: p.created_at,
    ...userInfo(p.user),
  }));

  const photoIds = data.photos.map((p) => p.id);
  const photoUserIds = data.photos.map((p) => p.user.id);

  const currentUser = await getCurrentUser();
  const currentUserId = currentUser?.userId;
  const userCanEdit = canEditFn(currentUser?.role);

  return (
    <main className="flex flex-col items-center px-4 py-8 sm:py-12 min-h-screen">
      <div className="w-full max-w-2xl mx-auto">
        {/* Back link */}
        <a
          href={`/meetups/${id}`}
          style={{
            fontFamily: "var(--font-body)",
            fontSize: "0.9rem",
            color: "var(--color-clay-rust)",
            textDecoration: "underline",
            textUnderlineOffset: "3px",
            display: "inline-block",
            marginBottom: "1rem",
          }}
        >
          ← back to meetup
        </a>

        {/* Heading */}
        <h1
          className="leading-tight mb-6"
          style={{
            fontFamily: "var(--font-hand)",
            fontSize: "clamp(1.75rem, 6vw, 2.75rem)",
            fontWeight: 700,
            color: "#B85C2A",
          }}
        >
          what we made @ {meetup.title}
        </h1>

        {/* Upload section — friends only */}
        {currentUser && userCanEdit && (
          <WobblyCard tone="warm" className="mb-6">
            <h2
              className="mb-4 flex items-center gap-1.5"
              style={{
                fontFamily: "var(--font-hand)",
                fontSize: "1.2rem",
                color: "#2C1810",
              }}
            >
              share a photo <DoodleIcon name="camera" size={18} color="#2C1810" />
            </h2>
            <PhotoUploader meetupId={id} />
          </WobblyCard>
        )}

        {currentUser && !userCanEdit && (
          <WobblyCard className="mb-6">
            <p
              className="flex items-center gap-1"
              style={{
                fontFamily: "var(--font-body)",
                fontSize: "0.92rem",
                color: "var(--color-clay-ink-muted)",
                fontStyle: "italic",
              }}
            >
              friends can upload photos — ask for the password <DoodleIcon name="secret" size={16} color="var(--color-clay-ink-muted)" />
            </p>
          </WobblyCard>
        )}

        {!currentUser && (
          <WobblyCard className="mb-6">
            <p
              style={{
                fontFamily: "var(--font-body)",
                fontSize: "0.95rem",
                color: "var(--color-clay-ink-muted)",
              }}
            >
              <a href="/login" style={{ color: "#B85C2A", textDecoration: "underline" }}>
                log in
              </a>{" "}
              to share your photos!
            </p>
          </WobblyCard>
        )}

        {/* Gallery grid */}
        <GalleryGrid
          photos={photos}
          photoIds={photoIds}
          currentUserId={currentUserId}
          photoUserIds={photoUserIds}
          deleteSlot={(photoId) => <DeletePhotoButton photoId={photoId} />}
        />
      </div>
    </main>
  );
}
