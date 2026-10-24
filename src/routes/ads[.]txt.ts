import { createFileRoute } from "@tanstack/react-router";
import { adsTxt } from "@/lib/ads";

// Public ads.txt for sailor.build and every game address (the hosting worker forwards ?game=<slug or domain>).
// Lists Sailor's Google publisher, partner lines from SAILOR_ADS_TXT, and a creator's own publisher for their game.
export const Route = createFileRoute("/ads.txt")({
  server: {
    handlers: {
      GET: async ({ request }) => {
        const pubs: string[] = [];
        const own = process.env["SAILOR_ADSENSE_CLIENT"]?.trim();
        if (own) pubs.push(own);
        const game = (new URL(request.url).searchParams.get("game") ?? "").toLowerCase().slice(0, 253);
        if (/^[a-z0-9.-]+$/.test(game)) {
          try {
            const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
            const domain = game.includes(".");
            const { data } = await supabaseAdmin.rpc("public_game_by_host" as never, { _slug: domain ? null : game, _domain: domain ? game : null } as never);
            const row = (data as unknown as { id: string }[] | null)?.[0];
            if (row) {
              const { servingPublisher } = await import("@/lib/ads.server");
              const s = await servingPublisher(row.id);
              if (s?.publisher && s.cfg.mode === "byo") pubs.push(s.publisher);
            }
          } catch { /* ads.txt still lists Sailor's lines */ }
        }
        return new Response(adsTxt(pubs, process.env["SAILOR_ADS_TXT"] ?? ""), {
          headers: { "content-type": "text/plain; charset=utf-8", "cache-control": "public, max-age=300" },
        });
      },
    },
  },
});
