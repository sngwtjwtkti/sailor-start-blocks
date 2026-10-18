import { createFileRoute } from "@tanstack/react-router";
import { UUID_RE } from "@/lib/push";

// Players opt into notifications for one shared game. Accepts only push-service URLs and shared games.
export const Route = createFileRoute("/api/public/push/subscribe")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        let b: { game?: unknown; sub?: { endpoint?: unknown; keys?: { p256dh?: unknown; auth?: unknown } } };
        try { b = await request.json(); } catch { return Response.json({ error: "bad json" }, { status: 400 }); }
        const game = String(b.game ?? ""), ep = String(b.sub?.endpoint ?? "");
        const p256dh = String(b.sub?.keys?.p256dh ?? ""), auth = String(b.sub?.keys?.auth ?? "");
        if (!UUID_RE.test(game) || !/^https:\/\/[^\s]{8,}$/.test(ep) || ep.length > 1000 || !p256dh || p256dh.length > 200 || !auth || auth.length > 100)
          return Response.json({ error: "invalid" }, { status: 400 });
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: g } = await supabaseAdmin.from("games").select("id").eq("id", game).eq("is_public", true).maybeSingle();
        if (!g) return Response.json({ error: "game not shared" }, { status: 404 });
        const { error } = await supabaseAdmin
          .from("push_subscriptions" as never)
          .upsert({ game_id: game, endpoint: ep, p256dh, auth } as never, { onConflict: "game_id,endpoint" });
        if (error) return Response.json({ error: "could not save" }, { status: 500 });
        return Response.json({ ok: true });
      },
    },
  },
});
