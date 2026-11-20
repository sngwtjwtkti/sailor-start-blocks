import { createFileRoute } from "@tanstack/react-router";
import { UUID_RE } from "@/lib/push";
import { creatorEarningCents } from "@/lib/shop";

// Players start a purchase from a published game. Price and item come only from the
// creator's saved catalog; the client can't change them. Returns a Stripe Checkout URL.
const BUYER = /^[a-z0-9-]{8,64}$/i;

export const Route = createFileRoute("/api/public/shop/checkout")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const b = (await request.json().catch(() => null)) as { game?: string; item?: string; buyer?: string; back?: string } | null;
        if (!b || !UUID_RE.test(String(b.game)) || !BUYER.test(String(b.buyer)) || typeof b.item !== "string")
          return Response.json({ error: "Invalid purchase" }, { status: 400 });
        let back: URL;
        try { back = new URL(String(b.back)); if (back.protocol !== "https:" && back.hostname !== "localhost") throw 0; } catch { return Response.json({ error: "Invalid return address" }, { status: 400 }); }
        const { readShop, createShopSession } = await import("@/lib/shop.server");
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: g } = await supabaseAdmin.from("games").select("owner_id,title,is_public,slug,custom_domain").eq("id", b.game!).maybeSingle();
        if (!g || !g.is_public) return Response.json({ error: "This game isn't shared" }, { status: 404 });
        // Only return to this game's own addresses.
        const root = (process.env["SAILOR_ROOT_DOMAIN"] ?? "sailor.games").toLowerCase();
        const h = back.hostname.toLowerCase();
        const okHost = h === "localhost" || h === "sailor.build" || h.endsWith(".lovable.app") || (g.slug && h === `${g.slug}.${root}`) || (g.custom_domain && h === g.custom_domain.toLowerCase());
        if (!okHost) return Response.json({ error: "Invalid return address" }, { status: 400 });
        const item = (await readShop(b.game!))?.items.find((i) => i.id === b.item);
        if (!item) return Response.json({ error: "This item isn't for sale" }, { status: 404 });
        const ret = `${back.origin}${back.pathname}`;
        try {
          const s = await createShopSession(new URLSearchParams({
            mode: "payment",
            "line_items[0][quantity]": "1",
            "line_items[0][price_data][currency]": "usd",
            "line_items[0][price_data][unit_amount]": String(Math.round(item.priceUsd * 100)),
            "line_items[0][price_data][product_data][name]": `${item.name} · ${g.title}`.slice(0, 120),
            success_url: `${ret}?sl_shop={CHECKOUT_SESSION_ID}`,
            cancel_url: ret,
            client_reference_id: b.buyer!,
            "metadata[kind]": "shop",
            "metadata[game]": b.game!,
            "metadata[item]": item.id,
            "metadata[buyer]": b.buyer!,
            "metadata[owner]": g.owner_id,
            "metadata[creator_cents]": String(creatorEarningCents(item.priceUsd)),
          }));
          return Response.json({ url: s.url });
        } catch (e) {
          return Response.json({ error: e instanceof Error ? e.message : "Shop unavailable" }, { status: 503 });
        }
      },
    },
  },
});
