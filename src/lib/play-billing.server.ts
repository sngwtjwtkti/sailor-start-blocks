// Google Play Billing for Sailor games packaged as Android apps. Uses the creator's own
// service-account key (android-keys/<game>/play-key.json): Google pays the creator directly.
const API = "https://androidpublisher.googleapis.com/androidpublisher/v3/applications/";

type Key = { client_email: string; private_key: string; token_uri?: string };

const b64u = (b: ArrayBuffer | Uint8Array | string) => {
  const bytes = typeof b === "string" ? new TextEncoder().encode(b) : new Uint8Array(b as ArrayBuffer);
  let s = ""; for (const x of bytes) s += String.fromCharCode(x);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
};

async function accessToken(k: Key) {
  const der = Uint8Array.from(atob(k.private_key.replace(/-----[^-]+-----|\s/g, "")), (c) => c.charCodeAt(0));
  const pk = await crypto.subtle.importKey("pkcs8", der, { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" }, false, ["sign"]);
  const aud = k.token_uri || "https://oauth2.googleapis.com/token", now = Math.floor(Date.now() / 1000);
  const body = b64u(JSON.stringify({ alg: "RS256", typ: "JWT" })) + "." + b64u(JSON.stringify({ iss: k.client_email, scope: "https://www.googleapis.com/auth/androidpublisher", aud, iat: now, exp: now + 3600 }));
  const sig = await crypto.subtle.sign("RSASSA-PKCS1-v1_5", pk, new TextEncoder().encode(body));
  const r = await fetch(aud, { method: "POST", headers: { "content-type": "application/x-www-form-urlencoded" }, body: "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion=" + body + "." + b64u(sig) });
  const j = (await r.json()) as { access_token?: string };
  if (!j.access_token) throw new Error("Google Play refused the key");
  return j.access_token;
}

/** Loads the creator's key and the game's Android package name, or null when not set up. */
export async function playContext(game: string) {
  const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
  const f = await supabaseAdmin.storage.from("android-keys").download(`${game}/play-key.json`);
  if (f.error || !f.data) return null;
  let key: Key; try { key = JSON.parse(await f.data.text()); } catch { return null; }
  const { data: app } = await supabaseAdmin.from("android_apps").select("package_name").eq("game_id", game).maybeSingle();
  if (!app?.package_name) return null;
  return { key, pkg: app.package_name as string };
}

/** A Play product purchase counts only when purchased (0), for this item, and not refunded/test-cancelled. */
export function playPurchaseValid(p: { purchaseState?: number; productId?: string } | null, item: string) {
  return !!p && p.purchaseState === 0 && (p.productId === undefined || p.productId === item);
}

export async function verifyPlayPurchase(game: string, item: string, token: string) {
  const c = await playContext(game);
  if (!c) throw new Error("Google Play billing is not connected for this game");
  const at = await accessToken(c.key), H = { authorization: "Bearer " + at };
  const url = `${API}${encodeURIComponent(c.pkg)}/purchases/products/${encodeURIComponent(item)}/tokens/${encodeURIComponent(token)}`;
  const r = await fetch(url, { headers: H });
  if (!r.ok) return { ok: false as const };
  const p = (await r.json()) as { purchaseState?: number; acknowledgementState?: number; orderId?: string };
  if (!playPurchaseValid({ ...p, productId: item }, item)) return { ok: false as const };
  if (p.acknowledgementState !== 1) await fetch(url + ":acknowledge", { method: "POST", headers: { ...H, "content-type": "application/json" }, body: "{}" }).catch(() => {});
  return { ok: true as const, orderId: p.orderId || token.slice(0, 40) };
}

/** Creates/updates the creator's Play in-app products to match the saved shop (best effort). */
export async function syncPlayProducts(game: string, items: { id: string; name: string; priceUsd: number }[]) {
  const c = await playContext(game);
  if (!c) return { synced: 0, connected: false };
  const at = await accessToken(c.key);
  let synced = 0;
  for (const it of items) {
    const body = { packageName: c.pkg, sku: it.id, status: "active", purchaseType: "managedUser", defaultLanguage: "en-US",
      defaultPrice: { priceMicros: String(Math.round(it.priceUsd * 1e6)), currency: "USD" },
      listings: { "en-US": { title: it.name.slice(0, 55), description: it.name.slice(0, 80) } } };
    const r = await fetch(`${API}${encodeURIComponent(c.pkg)}/inappproducts/${encodeURIComponent(it.id)}?allowMissing=true&autoConvertMissingPrices=true`, {
      method: "PUT", headers: { authorization: "Bearer " + at, "content-type": "application/json" }, body: JSON.stringify(body) }).catch(() => null);
    if (r?.ok) synced++;
  }
  return { synced, connected: true };
}
