import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";

// Sailor store. GET is public (feed, categories, search, creator page, one game); POST { action: "review" } is the owner's
// publish hook that runs the automated content review. Rating, reporting and remixing go through the signed-in browser client
// (store_rate / store_report / store_remix are security-definer functions keyed on auth.uid()).
const CATEGORIES = ["action", "racing", "puzzle", "platformer", "arcade", "shooter", "sports", "casual", "strategy", "adventure", "lab"] as const;
const Q = z.object({
  view: z.enum(["feed", "categories", "creator", "game"]).default("feed"),
  category: z.enum(CATEGORIES).optional(), q: z.string().max(60).optional(), sort: z.enum(["new", "popular", "top"]).default("new"),
  creator: z.string().uuid().optional(), slug: z.string().regex(/^[a-z0-9-]{3,40}$/i).optional(),
  limit: z.coerce.number().int().min(1).max(60).default(24), offset: z.coerce.number().int().min(0).max(5000).default(0),
});
const Post = z.object({ action: z.literal("review"), game: z.string().uuid() });
const json = (b: unknown, status = 200, cache = "no-store") => Response.json(b, { status, headers: { "cache-control": cache } });

export const Route = createFileRoute("/api/store")({
  server: {
    handlers: {
      GET: async ({ request }) => {
        const p = Q.safeParse(Object.fromEntries(new URL(request.url).searchParams));
        if (!p.success) return json({ error: "Invalid request" }, 400);
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { withThumbnails } = await import("@/lib/store.server");
        const d = p.data; const cache = "public, max-age=30, stale-while-revalidate=120";
        if (d.view === "categories") { const r = await supabaseAdmin.rpc("store_categories" as never); return r.error ? json({ error: "Store unavailable" }, 503) : json({ categories: r.data }, 200, cache); }
        if (d.view === "creator") {
          if (!d.creator) return json({ error: "creator required" }, 400);
          const [c, f] = await Promise.all([supabaseAdmin.rpc("store_creator" as never, { _creator: d.creator } as never), supabaseAdmin.rpc("store_feed" as never, { _category: null, _q: null, _sort: d.sort, _creator: d.creator, _limit: d.limit, _offset: d.offset } as never)]);
          const row = (c.data as unknown[] | null)?.[0]; if (c.error || f.error) return json({ error: "Store unavailable" }, 503); if (!row) return json({ error: "Creator not found" }, 404);
          return json({ creator: row, games: await withThumbnails(supabaseAdmin, f.data as never[]) }, 200, cache);
        }
        if (d.view === "game") {
          if (!d.slug) return json({ error: "slug required" }, 400);
          const r = await supabaseAdmin.rpc("store_game" as never, { _slug: d.slug.toLowerCase() } as never); const row = (r.data as unknown[] | null)?.[0];
          if (r.error) return json({ error: "Store unavailable" }, 503); if (!row) return json({ error: "Game not found" }, 404);
          return json({ game: (await withThumbnails(supabaseAdmin, [row as never]))[0] }, 200, cache);
        }
        const r = await supabaseAdmin.rpc("store_feed" as never, { _category: d.category ?? null, _q: d.q ?? null, _sort: d.sort, _creator: null, _limit: d.limit, _offset: d.offset } as never);
        if (r.error) return json({ error: "Store unavailable" }, 503);
        return json({ games: await withThumbnails(supabaseAdmin, r.data as never[]), next: (r.data as unknown[]).length === d.limit ? d.offset + d.limit : null }, 200, cache);
      },
      POST: async ({ request }) => {
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        if (!token) return json({ error: "Please sign in" }, 401);
        const p = Post.safeParse(await request.json().catch(() => null));
        if (!p.success) return json({ error: "Invalid request" }, 400);
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: u } = await supabaseAdmin.auth.getUser(token);
        if (!u.user) return json({ error: "Please sign in again" }, 401);
        const { runReview } = await import("@/lib/store.server");
        const out = await runReview(supabaseAdmin, p.data.game, u.user.id);
        return out.error ? json({ error: out.error }, out.code) : json(out);
      },
    },
  },
});
