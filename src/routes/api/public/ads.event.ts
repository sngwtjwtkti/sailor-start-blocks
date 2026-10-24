import { createFileRoute } from "@tanstack/react-router";
import { UUID_RE } from "@/lib/push";

// Anonymous ad-view pings from published games. Only counts are logged; nothing private is returned.
export const Route = createFileRoute("/api/public/ads/event")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const b = (await request.json().catch(() => null)) as { game?: string; kind?: string } | null;
        if (!b || typeof b.game !== "string" || !UUID_RE.test(b.game) || !["reward", "interstitial"].includes(String(b.kind)))
          return new Response(null, { status: 204 });
        console.log(JSON.stringify({ ad_view: b.kind, game: b.game, at: new Date().toISOString() }));
        return new Response(null, { status: 204 });
      },
    },
  },
});
