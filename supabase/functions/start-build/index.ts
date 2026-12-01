// Recovered from the deployed Supabase edge function `start-build` (version 12, project "Sailor").
// Read-only copy so the repo matches production; it reads secrets from the environment only.
import { createClient } from "npm:@supabase/supabase-js@2.45.4";

// Starts a Sailor build for a game the signed-in user owns, then wakes the engine worker.
const CORS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Headers": "authorization, x-client-info, apikey, content-type",
  "Access-Control-Allow-Methods": "POST, OPTIONS",
};
const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { ...CORS, "Content-Type": "application/json" } });

const DAILY_LIMIT = Number(Deno.env.get("DAILY_BUILD_LIMIT") ?? "30");
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

Deno.serve(async (req) => {
  if (req.method === "OPTIONS") return new Response("ok", { headers: CORS });
  if (req.method !== "POST") return json({ error: "Use POST." }, 405);
  try {
    const url = Deno.env.get("SUPABASE_URL")!;
    const anon = Deno.env.get("SUPABASE_ANON_KEY")!;
    const service = Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!;
    const auth = req.headers.get("Authorization") ?? "";
    const userClient = createClient(url, anon, { global: { headers: { Authorization: auth } } });
    const { data: { user } } = await userClient.auth.getUser();
    if (!user) return json({ error: "Your session expired. Sign in again to build." }, 401);

    const body = await req.json().catch(() => ({}));
    const gameId = String(body.game_id ?? "");
    const request = body.request == null ? null : String(body.request).trim().slice(0, 2000) || null;
    if (!UUID.test(gameId)) return json({ error: "Missing game." }, 400);

    const admin = createClient(url, service, { auth: { persistSession: false } });
    const { data: game } = await admin.from("games").select("id, owner_id, status").eq("id", gameId).maybeSingle();
    if (!game || game.owner_id !== user.id) return json({ error: "Game not found." }, 404);

    const { data: active } = await admin.from("builds").select("id").eq("game_id", gameId).in("status", ["queued", "running"]).limit(1);
    if (active && active.length) return json({ error: "Sailor is already building this game.", build_id: active[0].id }, 409);

    const since = new Date(Date.now() - 24 * 3600 * 1000).toISOString();
    const { count } = await admin.from("builds").select("id", { count: "exact", head: true }).eq("owner_id", user.id).gte("created_at", since);
    if ((count ?? 0) >= DAILY_LIMIT) return json({ error: "You've reached today's build limit. It resets within 24 hours." }, 429);

    const { data: msg, error: mErr } = await admin.from("messages")
      .insert({ game_id: gameId, owner_id: user.id, role: "sailor", kind: "build", progress: 0, state: "running" })
      .select("id").single();
    if (mErr) throw mErr;
    const { data: build, error: bErr } = await admin.from("builds")
      .insert({ game_id: gameId, owner_id: user.id, request, message_id: msg.id })
      .select("id").single();
    if (bErr) throw bErr;
    await admin.from("games").update({ status: "building" }).eq("id", gameId);

    const worker = Deno.env.get("WORKER_URL");
    const secret = Deno.env.get("WORKER_SECRET");
    if (worker && secret) {
      try {
        await fetch(worker.replace(/\/$/, "") + "/build", {
          method: "POST",
          headers: { "content-type": "application/json", "x-sailor-secret": secret },
          body: JSON.stringify({ build_id: build.id }),
          signal: AbortSignal.timeout(4000),
        });
      } catch (_) { /* the worker also polls for queued builds */ }
    }
    return json({ build_id: build.id, message_id: msg.id });
  } catch (e) {
    console.error(e);
    return json({ error: "Couldn't start the build. Try again in a moment." }, 500);
  }
});
