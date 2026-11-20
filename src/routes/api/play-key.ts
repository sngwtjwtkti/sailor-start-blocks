import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";

// Creator's own Google Play service-account key, per game. Stored only in the private,
// service-only android-keys bucket; the browser only ever sees the service account email.
const Body = z.object({
  action: z.enum(["info", "save", "remove"]),
  game: z.string().uuid(),
  key: z.string().max(20000).optional(),
});

export const Route = createFileRoute("/api/play-key")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        if (!token) return Response.json({ error: "Please sign in" }, { status: 401 });
        const p = Body.safeParse(await request.json().catch(() => null));
        if (!p.success) return Response.json({ error: "Something was missing. Please try again." }, { status: 400 });
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: u } = await supabaseAdmin.auth.getUser(token);
        if (!u.user) return Response.json({ error: "Please sign in again" }, { status: 401 });
        const { data: g } = await supabaseAdmin.from("games").select("id").eq("id", p.data.game).eq("owner_id", u.user.id).maybeSingle();
        if (!g) return Response.json({ error: "This game is not in your account" }, { status: 404 });
        const bucket = supabaseAdmin.storage.from("android-keys");
        const keyPath = `${p.data.game}/play-key.json`, statusPath = `${p.data.game}/play-status.json`;
        const read = async (path: string) => {
          const f = await bucket.download(path);
          if (f.error || !f.data) return null;
          try { return JSON.parse(await f.data.text()); } catch { return null; }
        };
        if (p.data.action === "save") {
          let k: { type?: string; client_email?: string; private_key?: string };
          try { k = JSON.parse(p.data.key ?? ""); } catch { k = {}; }
          if (k.type !== "service_account" || !k.client_email || !/BEGIN PRIVATE KEY/.test(k.private_key ?? ""))
            return Response.json({ error: "That file is not a Google service account key. Download the JSON key from Google Cloud." }, { status: 400 });
          const r = await bucket.upload(keyPath, new Blob([p.data.key!], { type: "application/json" }), { upsert: true, contentType: "application/json" });
          if (r.error) return Response.json({ error: "Could not save the key. Please try again." }, { status: 500 });
        } else if (p.data.action === "remove") {
          await bucket.remove([keyPath]);
        }
        const k = await read(keyPath);
        return Response.json({ connected: !!k, email: k?.client_email ?? null, upload: await read(statusPath) });
      },
    },
  },
});
