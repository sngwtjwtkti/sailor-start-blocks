import { createFileRoute } from "@tanstack/react-router";
import { UUID_RE } from "@/lib/push";

// Android app purchases: the game sends the Google Play purchase token; it counts only
// after Google confirms it was paid for this game's package and item.
const BUYER = /^[a-z0-9-]{8,64}$/i;

export const Route = createFileRoute("/api/public/shop/play")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const b = (await request.json().catch(() => null)) as { game?: string; item?: string; buyer?: string; token?: string } | null;
        if (!b || !UUID_RE.test(String(b.game)) || !BUYER.test(String(b.buyer)) || !/^[\w.-]{1,150}$/.test(String(b.item)) || !/^[\w.:-]{10,600}$/.test(String(b.token)))
          return Response.json({ error: "Invalid purchase" }, { status: 400 });
        const { readShop, readOrders, writeOrders, owned } = await import("@/lib/shop.server");
        if (!(await readShop(b.game!))?.items.some((i) => i.id === b.item)) return Response.json({ error: "This item isn't for sale" }, { status: 404 });
        const { verifyPlayPurchase } = await import("@/lib/play-billing.server");
        try {
          const v = await verifyPlayPurchase(b.game!, b.item!, b.token!);
          if (!v.ok) return Response.json({ error: "Google Play did not confirm this purchase" }, { status: 402 });
          const orders = await readOrders(b.game!, b.buyer!);
          const key = "gp:" + v.orderId;
          const fresh = !orders.sessions[key];
          if (fresh) { orders.sessions[key] = b.item!; await writeOrders(b.game!, b.buyer!, orders); }
          return Response.json({ owned: owned(orders), bought: fresh ? b.item : null });
        } catch (e) {
          return Response.json({ error: e instanceof Error ? e.message : "Google Play is unavailable" }, { status: 503 });
        }
      },
    },
  },
});
