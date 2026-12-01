import { notFound } from "next/navigation";
import { headers } from "next/headers";
import { apiGet, userInfo, type ApiUser } from "@/lib/api";
import { getCurrentUser, canEdit as canEditFn } from "@/lib/session";
import WobblyCard from "@/components/ui/WobblyCard";
import DoodleIcon from "@/components/ui/DoodleIcon";
import UserTag from "@/components/shared/UserTag";
import RsvpBar from "@/components/meetups/RsvpBar";
import type { UserInfo } from "@/components/meetups/RsvpBar";
import CommentThread from "@/components/meetups/CommentThread";
import type { CommentEntry } from "@/components/meetups/CommentThread";
import AddToCalendar from "@/components/meetups/AddToCalendar";
import { formatLongDate, formatTime12h } from "@/lib/dates";
import { feedToken } from "@/lib/ics";

interface MeetupDetailPageProps {
  params: Promise<{ id: string }>;
}


export default async function MeetupDetailPage({ params }: MeetupDetailPageProps) {
  const { id } = await params;

  // Build the feed URL for the subscribe widget
  const reqHeaders = await headers();
  const host = reqHeaders.get("host") ?? "localhost:3456";
  const token = feedToken();
  const feedUrl = `webcal://${host}/api/feed/${token}`;

  // Meetup + creator + RSVPs + comments in one API round trip
  const data = await apiGet<{
    meetup: { id: string; title: string; location: string; date: string; time: string; note: string | null; created_by: string; created_at: number };
    creator: ApiUser | null;
    rsvps: { status: "yes" | "no" | "maybe"; user: ApiUser }[];
    comments: { id: string; body: string; created_at: number; user: ApiUser }[];
  }>(`/meetups/${encodeURIComponent(id)}`, `/meetups/${id}`);

  if (!data) {
    notFound();
  }

  const { meetup } = data;
  const { creator } = data;

  // Group rsvps by status
  const grouped: { yes: UserInfo[]; no: UserInfo[]; maybe: UserInfo[] } = {
    yes: [],
    no: [],
    maybe: [],
  };
  for (const r of data.rsvps) {
    grouped[r.status].push(userInfo(r.user));
  }

  // Current user, their RSVP status, and their avatar for optimistic updates
  const currentUser = await getCurrentUser();
  const userCanEdit = canEditFn(currentUser?.role);
  let myStatus: "yes" | "no" | "maybe" | null = null;
  let myInfo: UserInfo | null = null;

  if (currentUser) {
    const myRsvp = data.rsvps.find((r) => r.user.id === currentUser.userId);
    myStatus = myRsvp?.status ?? null;
    if (myRsvp) {
      myInfo = userInfo(myRsvp.user);
    } else {
      const me = await apiGet<{ user: ApiUser | null }>("/me");
      if (me?.user) myInfo = userInfo(me.user);
    }
  }

  const commentEntries: CommentEntry[] = data.comments.map((c) => ({
    id: c.id,
    body: c.body,
    created_at: c.created_at,
    ...userInfo(c.user),
  }));

  return (
    <main className="flex flex-col items-center px-4 py-8 sm:py-12 min-h-screen">
      <div className="w-full max-w-2xl mx-auto">
        {/* Big title */}
        <h1
          className="leading-tight mb-6"
          style={{
            fontFamily: "var(--font-hand)",
            fontSize: "clamp(2rem, 7vw, 3rem)",
            fontWeight: 700,
            color: "#B85C2A",
          }}
        >
          {meetup.title}
        </h1>

        {/* Meetup details card */}
        <WobblyCard className="mb-6">
          <div className="flex flex-col gap-4">
            {/* Date + time */}
            <div className="flex items-start gap-3">
              <DoodleIcon name="calendar" size={24} color="#B85C2A" />
              <div>
                <p
                  style={{
                    fontFamily: "var(--font-hand)",
                    fontSize: "1.1rem",
                    color: "#2C1810",
                  }}
                >
                  {formatLongDate(meetup.date)}
                </p>
                <p
                  style={{
                    fontFamily: "var(--font-body)",
                    fontSize: "0.95rem",
                    color: "var(--color-clay-ink-muted)",
                  }}
                >
                  {formatTime12h(meetup.time)}
                </p>
              </div>
            </div>

            {/* Location */}
            <div className="flex items-center gap-3">
              <DoodleIcon name="pot" size={22} color="#B85C2A" />
              <p
                style={{
                  fontFamily: "var(--font-body)",
                  fontSize: "1rem",
                  color: "#2C1810",
                }}
              >
                {meetup.location}
              </p>
            </div>

            {/* Note (if any) */}
            {meetup.note && (
              <div
                className="px-3 py-2 rounded-lg"
                style={{
                  background: "rgba(44,24,16,0.04)",
                  border: "1px dashed rgba(44,24,16,0.2)",
                }}
              >
                <p
                  style={{
                    fontFamily: "var(--font-body)",
                    fontSize: "0.95rem",
                    color: "var(--color-clay-ink-muted)",
                    lineHeight: 1.6,
                    whiteSpace: "pre-wrap",
                    overflowWrap: "anywhere",
                  }}
                >
                  {meetup.note}
                </p>
              </div>
            )}

            {/* Hosted by */}
            {creator && (
              <div className="flex items-center gap-2 pt-1">
                <span
                  style={{
                    fontFamily: "var(--font-body)",
                    fontSize: "0.9rem",
                    color: "rgba(92,61,46,0.6)",
                  }}
                >
                  hosted by
                </span>
                <UserTag
                  user={{
                    name: creator.name,
                    avatarShape: creator.avatar_shape,
                    avatarGlaze: creator.avatar_glaze,
                    avatarPattern: creator.avatar_pattern,
                  }}
                />
              </div>
            )}
          </div>
        </WobblyCard>

        {/* Add to calendar */}
        <WobblyCard className="mb-6">
          <AddToCalendar
            meetup={{
              id: meetup.id,
              title: meetup.title,
              location: meetup.location,
              date: meetup.date,
              time: meetup.time,
              note: meetup.note ?? null,
              created_at: meetup.created_at,
            }}
            feedUrl={feedUrl}
          />
        </WobblyCard>

        {/* RSVP section */}
        <WobblyCard tone="warm" className="mb-6">
          <h2
            className="mb-4"
            style={{
              fontFamily: "var(--font-hand)",
              fontSize: "1.3rem",
              color: "#2C1810",
            }}
          >
            who&apos;s coming?
          </h2>
          {currentUser ? (
            <RsvpBar
              meetupId={id}
              myStatus={myStatus}
              myInfo={myInfo}
              grouped={grouped}
              canEdit={userCanEdit}
            />
          ) : (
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
              to RSVP!
            </p>
          )}
        </WobblyCard>

        {/* Comments section */}
        <WobblyCard>
          <h2
            className="mb-4 flex items-center gap-1.5"
            style={{
              fontFamily: "var(--font-hand)",
              fontSize: "1.3rem",
              color: "#2C1810",
            }}
          >
            chatter <DoodleIcon name="chat" size={20} color="#2C1810" />
          </h2>
          <CommentThread meetupId={id} comments={commentEntries} canEdit={userCanEdit} />
        </WobblyCard>

        {/* Gallery link */}
        <div className="mt-4 flex justify-center">
          <a
            href={`/meetups/${id}/gallery`}
            className="inline-flex items-center gap-2 px-5 py-2.5 rounded-lg"
            style={{
              fontFamily: "var(--font-hand)",
              fontSize: "1rem",
              color: "#2C1810",
              background: "rgba(232,213,176,0.6)",
              border: "2px solid rgba(44,24,16,0.3)",
              textDecoration: "none",
            }}
          >
            <DoodleIcon name="camera" size={18} color="#2C1810" /> what we made
          </a>
        </div>
      </div>
    </main>
  );
}
