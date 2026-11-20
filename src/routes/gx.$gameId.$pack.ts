import { createFileRoute } from "@tanstack/react-router";
import { IMMUTABLE, parseManifest, versionOf } from "@/lib/godot-shell";

// A published Godot game's data pack: /gx/<game>/<version>.pck. Only the currently shared version is served.
export const Route = createFileRoute("/gx/$gameId/$pack")({
  server: {
    handlers: {
      GET: async ({ params }) => {
        const nf = () => new Response("Not found", { status: 404 });
        const ver = /^(\d+)\.pck$/.exec(params.pack)?.[1];
        if (!ver || !/^[0-9a-f-]{36}$/i.test(params.gameId)) return nf();
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data } = await supabaseAdmin.rpc("public_game_bundle" as never, { _game: params.gameId } as never);
        const bundle = (data as unknown as { bundle_path: string }[] | null)?.[0]?.bundle_path;
        if (!bundle || versionOf(bundle) !== ver) return nf();
        const mf = await supabaseAdmin.storage.from("game-builds").download(bundle);
        const m = mf.data ? parseManifest(await mf.data.text()) : null;
        if (!m) return nf();
        const f = await supabaseAdmin.storage.from("game-builds").download(m.pck);
        if (f.error || !f.data) return nf();
        return new Response(f.data.stream(), { headers: { "content-type": "application/octet-stream", "content-length": String(f.data.size), "cache-control": IMMUTABLE } });
      },
    },
  },
});
