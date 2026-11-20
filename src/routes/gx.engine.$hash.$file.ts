import { createFileRoute } from "@tanstack/react-router";
import { ENGINE_FILES, ENGINE_FILE_RE, IMMUTABLE } from "@/lib/godot-shell";

// Shared Godot engine runtime, content-addressed: downloaded once, cached for every Sailor game.
export const Route = createFileRoute("/gx/engine/$hash/$file")({
  server: {
    handlers: {
      GET: async ({ params }) => {
        const type = ENGINE_FILES[params.file];
        if (!type || !ENGINE_FILE_RE.test(params.hash)) return new Response("Not found", { status: 404 });
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const f = await supabaseAdmin.storage.from("game-builds").download(`godot-engine/${params.hash}/${params.file}`);
        if (f.error || !f.data) return new Response("Not found", { status: 404 });
        return new Response(f.data.stream(), { headers: { "content-type": type, "cache-control": IMMUTABLE, "access-control-allow-origin": "*" } });
      },
    },
  },
});
