import Link from "next/link";
import { notFound, redirect } from "next/navigation";
import { santaGet, type WishItem } from "@/lib/santa/api";
import SantaShell from "@/components/santa/SantaShell";
import WobblyCard from "@/components/ui/WobblyCard";

export { santaMetadata as generateMetadata } from "@/lib/santa/metadata";

export default async function WishlistPage({ params }: { params: Promise<{ userId: string }> }) {
  const { userId } = await params;
  const data = await santaGet<{ person: { id: string; name: string }; items: WishItem[] }>(`/wishlists/${encodeURIComponent(userId)}`);
  if (!data) notFound();
  const { ctx, person, items } = data;
  if (person.id === ctx.user.id) redirect("/santa/me");

  return (
    <SantaShell isOrganizer={ctx.is_organizer}>
      <Link href="/santa/wishlists" className="font-hand text-lg hover:underline">← all lists</Link>
      <h1 className="text-4xl mt-2 mb-4">{person.name}&apos;s wish list</h1>
      <WobblyCard>
        {items.length === 0 ? (
          <p style={{ color: "var(--color-clay-ink-muted)" }}>{person.name} hasn&apos;t written anything yet. surprise them!</p>
        ) : (
          <ol className="flex flex-col gap-3">
            {items.map((i, n) => (
              <li key={i.id} className="flex gap-3">
                <span className="font-hand text-xl" style={{ color: "var(--accent)" }}>{n + 1}.</span>
                <div>
                  <div className="text-lg">{i.url ? <a href={i.url} target="_blank" rel="noreferrer" className="underline">{i.title}</a> : i.title}</div>
                  {i.price_note && <div className="text-sm" style={{ color: "var(--color-clay-ink-muted)" }}>{i.price_note}</div>}
                </div>
              </li>
            ))}
          </ol>
        )}
      </WobblyCard>
    </SantaShell>
  );
}
