import { buildPushPayload } from "@block65/webcrypto-web-push";
import { VAPID_PUBLIC_KEY } from "@/lib/push";
import { sendFcm } from "@/lib/fcm.server";

// Every notification event Sailor can send, with whether it is on by default.
// Delivery is free: browser Web Push (VAPID) straight to the user's installed app or browser.
export const NOTIFY_EVENTS: Record<string, { on: boolean }> = {
  build_ready: { on: true },
  build_failed: { on: true },
  build_paused: { on: true },
  credits_low: { on: true },
  purchase: { on: true },
  first_player: { on: true },
  player_milestone: { on: true },
};

type Sub = { id: string; endpoint: string; p256dh: string; auth: string };

export async function notifyUser(o: { userId: string; event: string; gameId?: string | null; title: string; body: string; url?: string }) {
  if (!(o.event in NOTIFY_EVENTS)) return { sent: 0, skipped: "unknown_event" };
  const priv = process.env["VAPID_PRIVATE_KEY"];
  if (!priv) return { sent: 0, skipped: "not_configured" };
  const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
  const db = supabaseAdmin as any;
  const { data: prof } = await db.from("profiles").select("notif_prefs").eq("id", o.userId).maybeSingle();
  const prefs = (prof?.notif_prefs ?? {}) as Record<string, unknown>;
  if (prefs["master"] === false) return { sent: 0, skipped: "master_off" };
  const enabled = prefs[o.event] === undefined ? (NOTIFY_EVENTS[o.event]?.on ?? true) : prefs[o.event] === true;
  if (!enabled) return { sent: 0, skipped: "event_off" };
  const { data: subs } = await db.from("user_push_subscriptions").select("id,endpoint,p256dh,auth").eq("user_id", o.userId).limit(20);
  const list = (subs ?? []) as Sub[];
  const vapid = { subject: "mailto:hello@sailor.game", publicKey: VAPID_PUBLIC_KEY, privateKey: priv };
  const msg = { data: { title: o.title, body: o.body, url: o.url || "/", ...(o.gameId ? { game: o.gameId } : {}), tag: o.event + (o.gameId ? ":" + o.gameId : "") }, options: { ttl: 86400, urgency: "normal" as const } };
  let sent = 0;
  const dead: string[] = [];
  await Promise.all(list.map(async (s) => {
    try {
      const p = await buildPushPayload(msg, { endpoint: s.endpoint, expirationTime: null, keys: { p256dh: s.p256dh, auth: s.auth } }, vapid);
      const r = await fetch(s.endpoint, p);
      if (r.ok) sent++; else if (r.status === 404 || r.status === 410) dead.push(s.id);
    } catch { /* ignore one bad device */ }
  }));
  if (dead.length) await db.from("user_push_subscriptions").delete().in("id", dead);
  // Android app devices (FCM)
  const { data: toks } = await db.from("user_fcm_tokens").select("token").eq("user_id", o.userId).limit(20);
  const f = await sendFcm(((toks ?? []) as { token: string }[]).map((t) => t.token), { title: o.title, body: o.body, url: o.url || "/", ...(o.gameId ? { game: o.gameId } : {}), tag: msg.data.tag });
  if (f.dead.length) await db.from("user_fcm_tokens").delete().in("token", f.dead);
  return { sent: sent + f.sent };
}
