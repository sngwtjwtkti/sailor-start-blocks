import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";
import { UUID_RE } from "@/lib/push";
import { validateCatalog, SHOP_CREATOR_SHARE } from "@/lib/shop";

// Creator shop settings for one game (owner-verified).
const Body = z.object({ game: z.string().regex(UUID_RE), action: z.enum(["info", "save"]), items: z.array(z.any()).optional() });

export const Route = createFileRoute("/api/shop")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        if (!token) return Response.json({ error: "Please sign in" }, { status: 401 });
        const p = Body.safeParse(await request.json().catch(() => null));
        if (!p.success) return Response.json({ error: "Invalid request" }, { status: 400 });
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: u } = await supabaseAdmin.auth.getUser(token);
        if (!u.user) return Response.json({ error: "Please sign in again" }, { status: 401 });
        const { data: g } = await supabaseAdmin.from("games").select("owner_id").eq("id", p.data.game).maybeSingle();
        if (!g || g.owner_id !== u.user.id) return Response.json({ error: "Not your game" }, { status: 403 });
        const { readShop, writeShop } = await import("@/lib/shop.server");
        let catalog = (await readShop(p.data.game)) ?? { items: [] };
        let play: { synced: number; connected: boolean; failed?: boolean } | null = null;
        if (p.data.action === "save") {
          const v = validateCatalog({ items: p.data.items ?? [] });
          if (!v.ok && (p.data.items ?? []).length) return Response.json({ error: v.error }, { status: 400 });
          catalog = v.ok ? v.catalog : { items: [] };
          try { await writeShop(p.data.game, catalog); } catch { return Response.json({ error: "Could not save the shop" }, { status: 500 }); }
          // Mirror the items into the creator's own Google Play listing when it's connected.
          const { syncPlayProducts } = await import("@/lib/play-billing.server");
          play = await syncPlayProducts(p.data.game, catalog.items).catch(() => ({ synced: 0, connected: true, failed: true }));
        }
        return Response.json({ items: catalog.items, ready: !!process.env["STRIPE_SECRET_KEY"], creator_share: SHOP_CREATOR_SHARE, play });
      },
    },
  },
});
