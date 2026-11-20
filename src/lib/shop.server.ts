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

export async function stripe(path: string, form?: URLSearchParams) {
  const key = process.env["STRIPE_SECRET_KEY"];
  if (!key) throw new Error("The shop is not available yet");
  const r = await fetch(`https://api.stripe.com/v1/${path}`, {
    method: form ? "POST" : "GET",
    headers: { authorization: `Bearer ${key}`, ...(form ? { "content-type": "application/x-www-form-urlencoded" } : {}) },
    body: form ?? null,
  });
  const j = (await r.json()) as any;
  if (!r.ok) throw new Error(j.error?.message ?? "Payment service error");
  return j;
}

/** Sum of the creator's recorded sales, in cents. */
export async function earningsCents(owner: string) {
  const a = await admin();
  const { data } = await a.storage.from("game-builds").list(`shop-earnings/${owner}`, { limit: 1000 });
  let total = 0, sales = 0;
  for (const f of data ?? []) {
    const r = await readJson<{ cents: number }>(`shop-earnings/${owner}/${f.name}`);
    if (r) { total += r.cents; sales++; }
  }
  return { total, sales };
}
