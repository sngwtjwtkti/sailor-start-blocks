import { createFileRoute } from "@tanstack/react-router";

// Credit packs, priced in US dollars only.
export const Route = createFileRoute("/api/credits/prices")({
  server: {
    handlers: {
      GET: async () => {
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data, error } = await (supabaseAdmin as any).from("credit_packs").select("id,name,credits,price_usd").eq("active", true).order("price_usd");
        if (error) return Response.json({ error: "Could not load prices" }, { status: 503 });
        const plan = Number(process.env["CREATOR_MONTHLY_USD"] || 0);
        return Response.json({ packs: data ?? [], creator_monthly_usd: plan > 0 ? plan : null }, { headers: { "cache-control": "no-store" } });
      },
    },
  },
});
