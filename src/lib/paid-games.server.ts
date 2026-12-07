import { creatorEarningCents } from "@/lib/shop";

// Paid games: one-time price for a whole game. Price lives on games.price_cents; a purchase row holds the buyer's access key.
// The game server lets a request in only with a valid key (?k= once, then an HttpOnly cookie). Owners get a free key.
export const PRICE_MIN = 99, PRICE_MAX = 2999;
const admin = async () => (await import("@/integrations/supabase/client.server")).supabaseAdmin as any;
const KEY = /^[a-f0-9]{32,80}$/;
const esc = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

export async function priceOf(game: string): Promise<number | null> {
  const { data, error } = await (await admin()).from("games").select("price_cents").eq("id", game).maybeSingle();
  if (error) return null; // before the migration is applied every game stays free
  return data?.price_cents ?? null;
}

export async function withPrices<T extends { id: string }>(rows: T[]): Promise<(T & { price_cents: number | null })[]> {
  if (!rows.length) return [];
  const { data } = await (await admin()).from("games").select("id,price_cents").in("id", rows.map((r) => r.id));
  const m = new Map<string, number | null>((data ?? []).map((r: any) => [r.id, r.price_cents]));
  return rows.map((r) => ({ ...r, price_cents: m.get(r.id) ?? null }));
}

/** Records a paid Checkout session exactly once (webhook and the buyer's return both call this). */
export async function fulfilGamePurchase(sessionId: string) {
  const { stripe, writeJson, readJson, sweepTransfers } = await import("@/lib/shop.server");
  const s = await stripe(`checkout/sessions/${sessionId}?expand[]=payment_intent`);
  const m = s.metadata ?? {};
  if (s.payment_status !== "paid" || m.kind !== "game_purchase" || !m.game || !m.buyer) return null;
  const a = await admin();
  const cents = Number(s.amount_total) || 0, creator = Number(m.creator_cents) || 0;
  const ins = await a.from("game_purchases").insert({ game_id: m.game, buyer: m.buyer, amount_cents: cents, creator_cents: creator, stripe_session: s.id });
  if (ins.error && !/duplicate|unique/i.test(ins.error.message)) throw new Error(ins.error.message);
  if (!ins.error) {
    const charge = typeof s.payment_intent === "object" ? s.payment_intent?.latest_charge : undefined;
    await writeJson(`shop-earnings/${m.owner}/${s.id}.json`, { game: m.game, item: "game", cents: creator, gross: cents, at: new Date().toISOString(), ...(charge ? { charge } : {}) }, false).catch(() => {});
    const rec = await readJson<{ connect?: string; connect_ready?: boolean }>(`payouts/${m.owner}.json`);
    if (rec?.connect && rec.connect_ready) await sweepTransfers(m.owner, rec.connect).catch(() => {});
  }
  return { game: m.game as string, buyer: m.buyer as string };
}

/** Access key for a signed-in user: their purchase, or a zero-amount key for the game's owner. */
export async function accessKey(game: string, user: string): Promise<string | null> {
  const a = await admin();
  const got = await a.from("game_purchases").select("access_key").eq("game_id", game).eq("buyer", user).maybeSingle();
  if (got.data?.access_key) return got.data.access_key;
  const g = await a.from("games").select("owner_id").eq("id", game).maybeSingle();
  if (g.data?.owner_id !== user) return null;
  const ins = await a.from("game_purchases").insert({ game_id: game, buyer: user, amount_cents: 0, creator_cents: 0, stripe_session: `owner:${game}` });
  if (ins.error && !/duplicate|unique/i.test(ins.error.message)) return null;
  return (await a.from("game_purchases").select("access_key").eq("game_id", game).eq("buyer", user).maybeSingle()).data?.access_key ?? null;
}

export function checkoutForm(o: { game: string; title: string; priceCents: number; buyer: string; owner: string; slug: string; origin: string }) {
  return new URLSearchParams({
    mode: "payment",
    "line_items[0][quantity]": "1",
    "line_items[0][price_data][currency]": "usd",
    "line_items[0][price_data][unit_amount]": String(o.priceCents),
    "line_items[0][price_data][product_data][name]": o.title.slice(0, 120),
    success_url: `${o.origin}/?sl_buy={CHECKOUT_SESSION_ID}#/store/g-${o.slug}`,
    cancel_url: `${o.origin}/#/store/g-${o.slug}`,
    client_reference_id: o.buyer,
    "metadata[kind]": "game_purchase", "metadata[game]": o.game, "metadata[buyer]": o.buyer, "metadata[owner]": o.owner,
    "metadata[creator_cents]": String(creatorEarningCents(o.priceCents / 100)),
  });
}

/** Returns null when the request may play, otherwise the response to send instead of the game. */
export async function gate(game: string, request?: Request): Promise<Response | null> {
  const price = await priceOf(game);
  if (!price) return null;
  const url = request ? new URL(request.url) : null;
  const cookie = request?.headers.get("cookie")?.match(new RegExp(`(?:^|; )sl_k_${game}=([a-f0-9]+)`))?.[1];
  const key = url?.searchParams.get("k") ?? cookie ?? "";
  if (KEY.test(key)) {
    const ok = await (await admin()).from("game_purchases").select("id").eq("game_id", game).eq("access_key", key).maybeSingle();
    if (ok.data) {
      if (url?.searchParams.get("k")) return new Response(null, { status: 302, headers: { location: url.pathname, "set-cookie": `sl_k_${game}=${key}; Path=/; Max-Age=31536000; HttpOnly; Secure; SameSite=Lax`, "cache-control": "no-store" } });
      return null;
    }
  }
  const g = (await (await admin()).from("games").select("title,slug").eq("id", game).maybeSingle()).data;
  const dollars = (price / 100).toFixed(2);
  return new Response(
    `<!doctype html><meta name="viewport" content="width=device-width,initial-scale=1"><title>${esc(g?.title ?? "Game")} · Sailor</title><body style="font:16px system-ui;padding:32px;text-align:center;max-width:420px;margin:auto"><h1>${esc(g?.title ?? "This game")}</h1><p>This game costs $${dollars}. Buy it once and play on any phone, tablet or computer.</p><p><a href="https://sailor.build/#/store/g-${encodeURIComponent(g?.slug ?? "")}" target="_top" style="display:inline-block;padding:14px 22px;border-radius:14px;background:#0f202c;color:#fff;text-decoration:none;font-weight:600">Buy for $${dollars}</a></p></body>`,
    { status: 402, headers: { "content-type": "text/html; charset=utf-8", "cache-control": "no-store" } },
  );
}
