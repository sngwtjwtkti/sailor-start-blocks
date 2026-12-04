import { createFileRoute } from "@tanstack/react-router";
import { UUID_RE } from "@/lib/push";

// Called by database triggers (pg_net) with a shared secret. Sends one push to the user's devices.
export const Route = createFileRoute("/api/public/notify/event")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const secret = process.env["NOTIFY_SECRET"];
        const given = request.headers.get("x-notify-secret") ?? "";
        if (!secret || given.length !== secret.length || given !== secret) return Response.json({ error: "forbidden" }, { status: 403 });
        let b: { user_id?: unknown; event?: unknown; game_id?: unknown; url?: unknown; title?: unknown; body?: unknown };
        try { b = await request.json(); } catch { return Response.json({ error: "bad json" }, { status: 400 }); }
        const userId = String(b.user_id ?? ""), event = String(b.event ?? "");
        if (!UUID_RE.test(userId) || !event) return Response.json({ error: "invalid" }, { status: 400 });
        const gameId = b.game_id && UUID_RE.test(String(b.game_id)) ? String(b.game_id) : null;
        const url = String(b.url ?? "/");
        const { notifyUser } = await import("@/lib/notify.server");
        const r = await notifyUser({ userId, event, gameId, title: String(b.title ?? "Sailor").slice(0, 120), body: String(b.body ?? "").slice(0, 200), url: url.startsWith("/") ? url : "/" });
        return Response.json(r);
      },
    },
  },
});
