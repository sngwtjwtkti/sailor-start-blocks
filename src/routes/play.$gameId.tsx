import { createFileRoute } from "@tanstack/react-router";

// Public play page: anyone with the link plays a shared game, no Sailor login.
// Served from Sailor's own address so each game keeps its players' saves on this device.
const BADGE =
  '<a href="/" target="_top" style="position:fixed;left:10px;bottom:calc(10px + env(safe-area-inset-bottom,0px));z-index:2147483647;display:flex;align-items:center;gap:6px;padding:7px 12px;border-radius:999px;background:rgba(15,32,44,.82);color:#fff;font:600 12px/1 system-ui,-apple-system,sans-serif;text-decoration:none;backdrop-filter:blur(6px);box-shadow:0 2px 10px rgba(0,0,0,.25)">&#9973; Built on Sailor &middot; Make your own</a>';

function notFound() {
  return new Response(
    '<!doctype html><meta name="viewport" content="width=device-width,initial-scale=1"><title>Game not found · Sailor</title><body style="font:16px system-ui;padding:32px;text-align:center"><h1>This game isn\'t shared</h1><p>The creator may have made it private.</p><p><a href="/">Make your own game on Sailor</a></p>',
    { status: 404, headers: { "content-type": "text/html; charset=utf-8" } },
  );
}

export const Route = createFileRoute("/play/$gameId")({
  server: {
    handlers: {
      GET: async ({ params }) => {
        const id = params.gameId;
        if (!/^[0-9a-f-]{36}$/i.test(id)) return notFound();
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data } = await supabaseAdmin.rpc("public_game_bundle" as never, { _game: id } as never);
        const row = (data as unknown as { title: string; bundle_path: string }[] | null)?.[0];
        if (!row) return notFound();
        const file = await supabaseAdmin.storage.from("game-builds").download(row.bundle_path);
        if (file.error || !file.data) return notFound();
        let html = await file.data.text();
        // Free plan: Sailor badge on every shared game.
        html = html.includes("</body>") ? html.replace("</body>", BADGE + "</body>") : html + BADGE;
        return new Response(html, {
          headers: {
            "content-type": "text/html; charset=utf-8",
            "cache-control": "public, max-age=60",
            "x-frame-options": "SAMEORIGIN",
          },
        });
      },
    },
  },
});
