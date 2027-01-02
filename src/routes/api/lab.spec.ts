import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";

// Sailor Lab: typed idea -> validated game spec (Claude when a key is set, keyword compiler otherwise or on any failure).
// Signed-in only; a per-user hourly cap bounds spend (each call is one small-model request, well under a cent).
const Body = z.object({ prompt: z.string().min(3).max(400) });
const HOURLY = 20, hits = new Map<string, number[]>();

export const Route = createFileRoute("/api/lab/spec")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const parsed = Body.safeParse(await request.json().catch(() => null));
        if (!parsed.success) return Response.json({ error: "Invalid request" }, { status: 400 });
        const { specApi } = await import("@/lib/lab-build.server");
        const { makeSpec, anthropicCall } = await import("@/lib/lab-claude.server");
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        let call = null as ReturnType<typeof anthropicCall>;
        if (token) {
          const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
          const { data: u } = await supabaseAdmin.auth.getUser(token);
          if (u.user) {
            const now = Date.now(), recent = (hits.get(u.user.id) ?? []).filter(t => now - t < 3600_000);
            if (recent.length < HOURLY) { recent.push(now); call = anthropicCall(process.env["ANTHROPIC_API_KEY"]); }
            hits.set(u.user.id, recent);
          }
        }
        // Anonymous visitors and users over the cap still get a game: the free keyword compiler.
        const out = await makeSpec(parsed.data.prompt, specApi(), call);
        return Response.json({ spec: out.spec, source: out.source });
      },
    },
  },
});
