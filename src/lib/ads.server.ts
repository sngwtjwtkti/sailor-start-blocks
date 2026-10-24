import type { AdConfig } from "@/lib/ads";

// Ad settings live in private Storage (game-builds/ads/<game>.json), written only by the server.
// The creator's own publisher ID is encrypted with AES-GCM using ADS_ENC_KEY.

type Stored = AdConfig & { byo?: { iv: string; data: string; mask: string } };

async function key() {
  const secret = process.env["ADS_ENC_KEY"];
  if (!secret) throw new Error("Ad encryption is not configured");
  const raw = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(secret));
  return crypto.subtle.importKey("raw", raw, "AES-GCM", false, ["encrypt", "decrypt"]);
}
const b64 = (u: Uint8Array) => btoa(String.fromCharCode(...u));
const unb64 = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

export async function encrypt(text: string) {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const data = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv }, await key(), new TextEncoder().encode(text)));
  return { iv: b64(iv), data: b64(data) };
}
export async function decrypt(box: { iv: string; data: string }) {
  const out = await crypto.subtle.decrypt({ name: "AES-GCM", iv: unb64(box.iv) }, await key(), unb64(box.data));
  return new TextDecoder().decode(out);
}

const path = (game: string) => `ads/${game}.json`;

export async function readAds(game: string): Promise<Stored | null> {
  const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
  const f = await supabaseAdmin.storage.from("game-builds").download(path(game));
  if (f.error || !f.data) return null;
  try { return JSON.parse(await f.data.text()) as Stored; } catch { return null; }
}

export async function writeAds(game: string, cfg: Stored) {
  const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
  const body = new Blob([JSON.stringify({ ...cfg, updated_at: new Date().toISOString() })], { type: "application/json" });
  const r = await supabaseAdmin.storage.from("game-builds").upload(path(game), body, { upsert: true, contentType: "application/json" });
  if (r.error) throw new Error("Could not save ad settings");
}

/** Publisher to serve for a published game, or null when ads are off or not configured. */
export async function servingPublisher(game: string): Promise<{ publisher: string | null; cfg: AdConfig } | null> {
  const cfg = await readAds(game).catch(() => null);
  if (!cfg || cfg.mode === "off") return null;
  if (cfg.mode === "sailor") {
    // Null publisher = ads on but Sailor's account (AdSense or MCM child ID via PubGuru) not configured yet: serve the test stand-in.
    return { publisher: process.env["SAILOR_ADSENSE_CLIENT"]?.trim() || null, cfg };
  }
  if (!cfg.byo) return null;
  try { return { publisher: await decrypt(cfg.byo), cfg }; } catch { return null; }
}

export type { Stored as StoredAds };
