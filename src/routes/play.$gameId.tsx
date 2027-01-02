import { createFileRoute } from "@tanstack/react-router";

// Public play page: anyone with the link plays a shared game, no Sailor login.
export const Route = createFileRoute("/play/$gameId")({
  head: () => ({ meta: [
    { title: 'Play a Sailor game — Sailor' },
    { name: 'description', content: 'Play a game created with Sailor, directly in your browser.' },
    { property: 'og:title', content: 'Play a Sailor game — Sailor' },
    { property: 'og:description', content: 'Play a game created with Sailor, directly in your browser.' },
    { property: 'og:type', content: 'website' },
    { name: 'twitter:card', content: 'summary_large_image' },
  ] }),
  server: {
    handlers: {
      GET: async ({ params, request }) => {
        const { notFound, serveGame } = await import("@/lib/serve-game.server");
        const id = params.gameId;
        if (!/^[0-9a-f-]{36}$/i.test(id)) return notFound();
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data } = await supabaseAdmin.rpc("public_game_bundle" as never, { _game: id } as never);
        const row = (data as unknown as { title: string; bundle_path: string }[] | null)?.[0];
        if (!row) return notFound();
        return serveGame(id, row.bundle_path, true, request);
      },
    },
  },
});
