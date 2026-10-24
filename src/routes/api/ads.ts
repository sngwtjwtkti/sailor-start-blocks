import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";
import { UUID_RE } from "@/lib/push";
import { maskPublisher, normalizePublisher, SAILOR_CREATOR_SHARE } from "@/lib/ads";

// Creator ad connectors for one game: Sailor Ads (one click) or the creator's own Google account (encrypted).
const Body = z.object({
  game: z.string().regex(UUID_RE),
  action: z.enum(["info", "sailor", "byo", "off", "placements"]),
  publisher: z.string().max(40).optional(),
  rewarded: z.boolean().optional(),
  interstitial: z.boolean().optional(),
});

export const Route = createFileRoute("/api/ads")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        if (!token) return Response.json({ error: "Please sign in" }, { status: 401 });
        const parsed = Body.safeParse(await request.json().catch(() => null));
        if (!parsed.success) return Response.json({ error: "Invalid request" }, { status: 400 });
        const { game, action } = parsed.data;
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: u } = await supabaseAdmin.auth.getUser(token);
        if (!u.user) return Response.json({ error: "Please sign in again" }, { status: 401 });
        const { data: g } = await supabaseAdmin.from("games").select("owner_id").eq("id", game).maybeSingle();
        if (!g || g.owner_id !== u.user.id) return Response.json({ error: "Not your game" }, { status: 403 });

        const { readAds, writeAds, encrypt } = await import("@/lib/ads.server");
        let cfg = (await readAds(game)) ?? { mode: "off" as const, rewarded: true, interstitial: true };
        const sailorReady = !!process.env["SAILOR_ADSENSE_CLIENT"];
        try {
          if (action === "sailor") cfg = { ...cfg, mode: "sailor" };
          if (action === "off") cfg = { ...cfg, mode: "off" };
          if (action === "placements") cfg = { ...cfg, rewarded: parsed.data.rewarded ?? cfg.rewarded, interstitial: parsed.data.interstitial ?? cfg.interstitial };
          if (action === "byo") {
            const p = normalizePublisher(parsed.data.publisher ?? "");
            if (!p) return Response.json({ error: "That doesn't look like a Google publisher ID. It starts with ca-pub- followed by numbers." }, { status: 400 });
            cfg = { ...cfg, mode: "byo", byo: { ...(await encrypt(p)), mask: maskPublisher(p) } };
          }
          if (action !== "info") await writeAds(game, cfg);
        } catch (e) {
          return Response.json({ error: e instanceof Error ? e.message : "Could not save" }, { status: 500 });
        }
        return Response.json({
          mode: cfg.mode, rewarded: cfg.rewarded, interstitial: cfg.interstitial,
          byo_mask: cfg.byo?.mask ?? null, sailor_ready: sailorReady, creator_share: SAILOR_CREATOR_SHARE,
        });
      },
    },
  },
});
