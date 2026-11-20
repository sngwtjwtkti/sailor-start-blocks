import type { ShopCatalog } from "@/lib/shop";

// Shop data lives in private Storage, written only by the server:
//   shop/<game>.json                       catalog
//   shop-orders/<game>/<buyer>.json        verified paid sessions per buyer
//   shop-earnings/<owner>/<session>.json   one record per sale (creator share)
//   payouts/<owner>.json                   encrypted payout details

async function admin() { return (await import("@/integrations/supabase/client.server")).supabaseAdmin; }

export async function readJson<T>(path: string): Promise<T | null> {
  const f = await (await admin()).storage.from("game-builds").download(path);
  if (f.error || !f.data) return null;
  try { return JSON.parse(await f.data.text()) as T; } catch { return null; }
}
export async function writeJson(path: string, v: unknown, upsert = true) {
  const body = new Blob([JSON.stringify(v)], { type: "application/json" });
  const r = await (await admin()).storage.from("game-builds").upload(path, body, { upsert, contentType: "application/json" });
  if (r.error) throw new Error(r.error.message);
}

export const readShop = (game: string) => readJson<ShopCatalog>(`shop/${game}.json`);
export const writeShop = (game: string, c: ShopCatalog) => writeJson(`shop/${game}.json`, { ...c, updated_at: new Date().toISOString() });

export type Orders = { sessions: Record<string, string> }; // session id -> item id
export const readOrders = async (game: string, buyer: string) => (await readJson<Orders>(`shop-orders/${game}/${buyer}.json`)) ?? { sessions: {} };
export const writeOrders = (game: string, buyer: string, o: Orders) => writeJson(`shop-orders/${game}/${buyer}.json`, o);

export function owned(o: Orders) {
  const out: Record<string, number> = {};
  for (const item of Object.values(o.sessions)) out[item] = (out[item] ?? 0) + 1;
  return out;
}

export async function stripe(path: string, form?: URLSearchParams, idem?: string) {
  const key = process.env["STRIPE_SECRET_KEY"];
  if (!key) throw new Error("The shop is not available yet");
  const r = await fetch(`https://api.stripe.com/v1/${path}`, {
    method: form ? "POST" : "GET",
    headers: { authorization: `Bearer ${key}`, ...(form ? { "content-type": "application/x-www-form-urlencoded" } : {}), ...(idem ? { "idempotency-key": idem } : {}) },
    body: form ?? null,
  });
  const j = (await r.json()) as any;
  if (!r.ok) throw new Error(j.error?.message ?? "Payment service error");
  return j;
}

export type Earning = { game: string; item: string; cents: number; gross?: number; at: string; charge?: string; transfer?: string };
export type PayoutRecord = { method?: string; country?: string; name?: string; mask?: string; box?: { iv: string; data: string }; connect?: string };

/** Tax is added on top of the price where Stripe Tax applies; if Stripe Tax isn't switched on, checkout still works without it. */
export async function createShopSession(form: URLSearchParams) {
  const taxed = new URLSearchParams(form);
  taxed.set("automatic_tax[enabled]", "true");
  taxed.set("billing_address_collection", "auto");
  try { return await stripe("checkout/sessions", taxed); }
  catch (e) {
    if (/tax/i.test(e instanceof Error ? e.message : "")) return stripe("checkout/sessions", form);
    throw e;
  }
}

/** Sends every untransferred sale to the creator's connected Stripe account. Idempotent per sale. */
export async function sweepTransfers(owner: string, account: string) {
  const { data } = await (await admin()).storage.from("game-builds").list(`shop-earnings/${owner}`, { limit: 1000 });
  let sent = 0, cents = 0;
  for (const f of data ?? []) {
    const path = `shop-earnings/${owner}/${f.name}`;
    const r = await readJson<Earning>(path);
    if (!r || r.transfer || r.cents <= 0) continue;
    const form = new URLSearchParams({ amount: String(r.cents), currency: "usd", destination: account, "metadata[sale]": f.name, "metadata[game]": r.game });
    if (r.charge) form.set("source_transaction", r.charge);
    try {
      const t = await stripe("transfers", form, `sailor-sale-${f.name}`);
      await writeJson(path, { ...r, transfer: t.id });
      sent++; cents += r.cents;
    } catch { /* stays pending; retried on the next sale or visit */ }
  }
  return { sent, cents };
}

/** Sum of the creator's recorded sales, in cents. */
export async function earningsCents(owner: string) {
  const a = await admin();
  const { data } = await a.storage.from("game-builds").list(`shop-earnings/${owner}`, { limit: 1000 });
  let total = 0, sales = 0, paid = 0;
  for (const f of data ?? []) {
    const r = await readJson<Earning>(`shop-earnings/${owner}/${f.name}`);
    if (r) { total += r.cents; sales++; if (r.transfer) paid += r.cents; }
  }
  return { total, sales, paid };
}
