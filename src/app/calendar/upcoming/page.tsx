import Link from "next/link";
import { apiGet } from "@/lib/api";
import { todayISO } from "@/lib/dates";
import ViewToggle from "@/components/shared/ViewToggle";
import MeetupCard from "@/components/meetups/MeetupCard";
import DoodleIcon from "@/components/ui/DoodleIcon";

export default async function UpcomingPage() {
  const today = todayISO();

  // All upcoming meetups (date, then time) with their yes/maybe counts
  const upcomingMeetups =
    (await apiGet<{ id: string; title: string; location: string; date: string; time: string; yes: number; maybe: number }[]>(
      `/meetups/upcoming?from=${today}`,
      "/calendar/upcoming"
    )) ?? [];

  if (upcomingMeetups.length === 0) {
    return (
      <main className="flex flex-col flex-1 px-4 py-4 sm:px-6 sm:py-6 max-w-2xl mx-auto w-full">
        <div className="flex flex-wrap items-center justify-between gap-2 mb-6">
          <h1
            style={{
              fontFamily: "var(--font-hand)",
              fontSize: "clamp(1.3rem, 4vw, 1.7rem)",
              fontWeight: 700,
              color: "var(--color-clay-ink)",
              margin: 0,
            }}
          >
            upcoming
          </h1>
          <ViewToggle active="list" />
        </div>

        <div className="flex flex-col items-center gap-4 mt-10 text-center">
          <DoodleIcon name="leaf" size={44} color="var(--color-clay-rust)" />
          <p
            style={{
              fontFamily: "var(--font-hand)",
              fontSize: "1.2rem",
              color: "var(--color-clay-ink-muted)",
            }}
          >
            no pottery dates lined up... yet
          </p>
          <Link
            href="/meetups/new"
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 8,
              padding: "10px 20px",
              fontFamily: "var(--font-hand)",
              fontSize: "1rem",
              color: "var(--color-clay-cream)",
              background: "var(--color-clay-rust)",
              border: "2px solid var(--color-clay-ink)",
              borderRadius: 10,
              boxShadow: "2px 3px 0px #2C1810",
              textDecoration: "none",
            }}
          >
            <DoodleIcon name="pot" size={18} color="var(--color-clay-cream)" />
            plan a meetup
          </Link>
        </div>
      </main>
    );
  }

  const yesMap: Record<string, number> = {};
  const maybeMap: Record<string, number> = {};
  for (const m of upcomingMeetups) {
    yesMap[m.id] = m.yes;
    maybeMap[m.id] = m.maybe;
  }

  return (
    <main className="flex flex-col flex-1 px-4 py-4 sm:px-6 sm:py-6 max-w-2xl mx-auto w-full">
      {/* Top bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 mb-6">
        <h1
          style={{
            fontFamily: "var(--font-hand)",
            fontSize: "clamp(1.3rem, 4vw, 1.7rem)",
            fontWeight: 700,
            color: "var(--color-clay-ink)",
            margin: 0,
          }}
        >
          upcoming
        </h1>
        <ViewToggle active="list" />
      </div>

      {/* Meetup list */}
      <div className="flex flex-col gap-3">
        {upcomingMeetups.map((m) => (
          <MeetupCard
            key={m.id}
            id={m.id}
            title={m.title}
            location={m.location}
            date={m.date}
            time={m.time}
            yesCount={yesMap[m.id] ?? 0}
            maybeCount={maybeMap[m.id] ?? 0}
          />
        ))}
      </div>
    </main>
  );
}
