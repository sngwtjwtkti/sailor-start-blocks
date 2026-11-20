import { createFileRoute } from "@tanstack/react-router";
import { UUID_RE } from "@/lib/push";

// Returns what a player owns in one game. A returning Stripe session is verified with
// Stripe (paid, same game and buyer) before it counts, so links can't be forged.
const BUYER = /^[a-z0-9-]{8,64}$/i;

export const Route = createFileRoute("/api/public/shop/owned")({
  server: {
    handlers: {
      GET: async ({ request }) => {
        const q = new URL(request.url).searchParams;
        const game = q.get("game") ?? "", buyer = q.get("buyer") ?? "", session = q.get("session");
        if (!UUID_RE.test(game) || !BUYER.test(buyer)) return Response.json({ owned: {} });
        const { readOrders, writeOrders, owned, stripe, writeJson, readJson, sweepTransfers } = await import("@/lib/shop.server");
        const orders = await readOrders(game, buyer);
        let bought: string | null = null;
        if (session && /^cs_[A-Za-z0-9_]{10,200}$/.test(session) && !orders.sessions[session]) {
          try {
            const s = await stripe(`checkout/sessions/${session}?expand[]=payment_intent`);
            const m = s.metadata ?? {};
            if (s.payment_status === "paid" && m.kind === "shop" && m.game === game && m.buyer === buyer && m.item) {
              orders.sessions[session] = m.item;
              await writeOrders(game, buyer, orders);
              bought = m.item;
              const charge = typeof s.payment_intent === "object" ? s.payment_intent?.latest_charge : undefined;
              await writeJson(`shop-earnings/${m.owner}/${session}.json`, { game, item: m.item, cents: Number(m.creator_cents) || 0, gross: s.amount_total, at: new Date().toISOString(), ...(charge ? { charge } : {}) }, false).catch(() => {});
              // Creators with an active Stripe payout account get paid right away.
              const rec = await readJson<{ connect?: string; connect_ready?: boolean }>(`payouts/${m.owner}.json`);
              if (rec?.connect && rec.connect_ready) await sweepTransfers(m.owner, rec.connect).catch(() => {});
            }
          } catch { /* unverified sessions never count */ }
        }
        return Response.json({ owned: owned(orders), bought });
      },
    },
  },
});
