import { createFileRoute } from "@tanstack/react-router";

// A signed-in user adds (POST) or removes (DELETE) this device for their own notifications.
async function who(request: Request) {
  const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
  if (!token) return null;
  const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
  const { data } = await supabaseAdmin.auth.getUser(token);
  return data.user ?? null;
}

export const Route = createFileRoute("/api/push/me")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const u = await who(request);
        if (!u) return Response.json({ error: "Please sign in" }, { status: 401 });
        let b: { sub?: { endpoint?: unknown; keys?: { p256dh?: unknown; auth?: unknown } } };
        try { b = await request.json(); } catch { return Response.json({ error: "bad json" }, { status: 400 }); }
        const ep = String(b.sub?.endpoint ?? ""), p256dh = String(b.sub?.keys?.p256dh ?? ""), auth = String(b.sub?.keys?.auth ?? "");
        if (!/^https:\/\/[^\s]{8,}$/.test(ep) || ep.length > 1000 || !p256dh || p256dh.length > 200 || !auth || auth.length > 100)
          return Response.json({ error: "invalid" }, { status: 400 });
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { error } = await (supabaseAdmin as any).from("user_push_subscriptions").upsert(
          { user_id: u.id, endpoint: ep, p256dh, auth, user_agent: (request.headers.get("user-agent") ?? "").slice(0, 200) },
          { onConflict: "user_id,endpoint" });
        if (error) return Response.json({ error: "could not save" }, { status: 500 });
        return Response.json({ ok: true });
      },
      DELETE: async ({ request }) => {
        const u = await who(request);
        if (!u) return Response.json({ error: "Please sign in" }, { status: 401 });
        let b: { endpoint?: unknown } = {};
        try { b = await request.json(); } catch { /* remove all */ }
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        let q = (supabaseAdmin as any).from("user_push_subscriptions").delete().eq("user_id", u.id);
        if (b.endpoint) q = q.eq("endpoint", String(b.endpoint));
        await q;
        return Response.json({ ok: true });
      },
    },
  },
});
