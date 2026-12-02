import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";

// Sailor Lab: publish a prompt-built game as a real Sailor game (own row, version, private bundle, public link).
// Same rules as the rest of the app: bearer-verified owner, service-role writes, bundle under <owner>/<game>/v1/index.html.
const Body = z.object({ prompt: z.string().min(3).max(400), spec: z.record(z.string(), z.unknown()) });
const DAILY_LIMIT = 15;

export const Route = createFileRoute("/api/lab/publish")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        if (!token) return Response.json({ error: "Please sign in to publish" }, { status: 401 });
        const parsed = Body.safeParse(await request.json().catch(() => null));
        if (!parsed.success) return Response.json({ error: "Invalid request" }, { status: 400 });
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: u } = await supabaseAdmin.auth.getUser(token);
        if (!u.user) return Response.json({ error: "Please sign in again" }, { status: 401 });
        const owner = u.user.id;

        const { specApi, buildLabHtml } = await import("@/lib/lab-build.server");
        const problems = specApi().validate(parsed.data.spec);
        if (problems.length) return Response.json({ error: "That game spec isn't valid", problems }, { status: 400 });

        const since = new Date(Date.now() - 24 * 3600 * 1000).toISOString();
        const { count } = await supabaseAdmin.from("games").select("id", { count: "exact", head: true }).eq("owner_id", owner).eq("genre", "lab").gte("created_at", since);
        if ((count ?? 0) >= DAILY_LIMIT) return Response.json({ error: "Daily Lab publish limit reached. Try again tomorrow." }, { status: 429 });

        let html: string;
        try { html = await buildLabHtml(parsed.data.spec, new URL(request.url).origin); }
        catch (e) { return Response.json({ error: e instanceof Error ? e.message : "Build failed" }, { status: 500 }); }

        const title = String(parsed.data.spec["title"] ?? "Lab game").slice(0, 80);
        const manifest = { kind: "sailor-web", spec: parsed.data.spec };
        const { data: g, error: ge } = await supabaseAdmin.from("games")
          .insert({ owner_id: owner, title, prompt: parsed.data.prompt, genre: "lab", status: "ready", version: 1, manifest, is_public: false } as never)
          .select("id").single();
        if (ge || !g) return Response.json({ error: "Could not create the game" }, { status: 500 });
        const id = (g as { id: string }).id, path = `${owner}/${id}/v1/index.html`;
        const up = await supabaseAdmin.storage.from("game-builds").upload(path, new Blob([html], { type: "text/html" }), { contentType: "text/html", upsert: false });
        const rollback = async () => { await supabaseAdmin.from("games").delete().eq("id", id); };
        if (up.error) { await rollback(); return Response.json({ error: "Could not save the game files" }, { status: 500 }); }
        const { error: ve } = await supabaseAdmin.from("game_versions").insert({ game_id: id, owner_id: owner, version: 1, manifest, bundle_path: path } as never);
        if (ve) { await supabaseAdmin.storage.from("game-builds").remove([path]); await rollback(); return Response.json({ error: "Could not save the version" }, { status: 500 }); }
        const { error: pe } = await supabaseAdmin.from("games").update({ is_public: true } as never).eq("id", id);
        if (pe) return Response.json({ error: "Saved, but could not make it public" }, { status: 500 });
        // Same automated content check as app publishes (service-role publishes skip the pending gate, so run it here).
        await import("@/lib/store.server").then((m) => m.runReview(supabaseAdmin, id, owner)).catch(() => undefined);
        const { data: row } = await supabaseAdmin.from("games").select("slug").eq("id", id).maybeSingle();
        return Response.json({ id, title, slug: (row as { slug: string | null } | null)?.slug ?? null, url: `${new URL(request.url).origin}/play/${id}` });
      },
    },
  },
});
