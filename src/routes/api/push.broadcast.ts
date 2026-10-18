import { createFileRoute } from "@tanstack/react-router";
import { buildPushPayload } from "@block65/webcrypto-web-push";
import { BROADCAST_COOLDOWN_MS, UUID_RE, VAPID_PUBLIC_KEY } from "@/lib/push";

type Sub = { id: string; endpoint: string; p256dh: string; auth: string };

// A creator sends one notification to every player who opted in for their game.
export const Route = createFileRoute("/api/push/broadcast")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        if (!token) return Response.json({ error: "Please sign in" }, { status: 401 });
        let b: { game?: unknown; body?: unknown };
        try { b = await request.json(); } catch { return Response.json({ error: "bad json" }, { status: 400 }); }
        const game = String(b.game ?? ""), body = String(b.body ?? "").trim().slice(0, 180);
        if (!UUID_RE.test(game) || !body) return Response.json({ error: "Write a message first" }, { status: 400 });

        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: u } = await supabaseAdmin.auth.getUser(token);
        if (!u.user) return Response.json({ error: "Please sign in again" }, { status: 401 });
        const { data: g } = await supabaseAdmin.from("games").select("id,title,owner_id,is_public").eq("id", game).maybeSingle();
        if (!g || g.owner_id !== u.user.id) return Response.json({ error: "Not your game" }, { status: 403 });
        if (!(g as { is_public?: boolean }).is_public) return Response.json({ error: "Share your game first" }, { status: 400 });

        const since = new Date(Date.now() - BROADCAST_COOLDOWN_MS).toISOString();
        const { count } = await supabaseAdmin.from("push_broadcasts" as never).select("id", { count: "exact", head: true }).eq("game_id", game).gte("created_at", since);
        if ((count ?? 0) > 0) return Response.json({ error: "You can send one message every 10 minutes" }, { status: 429 });

        const priv = process.env["VAPID_PRIVATE_KEY"];
        if (!priv) return Response.json({ error: "Notifications aren't set up yet" }, { status: 500 });
        const vapid = { subject: "mailto:hello@sailor.game", publicKey: VAPID_PUBLIC_KEY, privateKey: priv };
        const { data: subs } = await supabaseAdmin.from("push_subscriptions" as never).select("id,endpoint,p256dh,auth").eq("game_id", game).limit(1000);
        const list = (subs ?? []) as unknown as Sub[];
        const url = new URL("/play/" + game, request.url).pathname;
        const msg = { data: { title: g.title, body, url, game }, options: { ttl: 86400, urgency: "normal" as const } };

        let sent = 0, failed = 0;
        const dead: string[] = [];
        for (let i = 0; i < list.length; i += 50) {
          await Promise.all(list.slice(i, i + 50).map(async (s) => {
            try {
              const p = await buildPushPayload(msg, { endpoint: s.endpoint, expirationTime: null, keys: { p256dh: s.p256dh, auth: s.auth } }, vapid);
              const r = await fetch(s.endpoint, p);
              if (r.ok) sent++; else { failed++; if (r.status === 404 || r.status === 410) dead.push(s.id); }
            } catch { failed++; }
          }));
        }
        if (dead.length) await supabaseAdmin.from("push_subscriptions" as never).delete().in("id", dead);
        await supabaseAdmin.from("push_broadcasts" as never).insert({ game_id: game, owner_id: u.user.id, title: g.title, body, sent, failed } as never);
        return Response.json({ sent, failed });
      },
    },
  },
});
