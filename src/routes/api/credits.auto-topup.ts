import { createFileRoute } from "@tanstack/react-router";

// Auto top-up: when the user's balance falls under their chosen threshold, charge their
// saved Stripe card for their chosen pack — off-session, like Lovable's auto recharge.
// Called by the app whenever the wallet repaints; it no-ops unless a charge is due.
export const Route = createFileRoute("/api/credits/auto-topup")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        if (!token) return Response.json({ error: "Please sign in" }, { status: 401 });
        const key = process.env["STRIPE_SECRET_KEY"];
        if (!key) return Response.json({ error: "Payments are not set up yet" }, { status: 503 });

        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: u } = await supabaseAdmin.auth.getUser(token);
        if (!u.user) return Response.json({ error: "Please sign in again" }, { status: 401 });

        const { data: prof } = await (supabaseAdmin as any)
          .from("profiles")
          .select("auto_topup, auto_topup_threshold, auto_topup_pack, stripe_customer_id")
          .eq("id", u.user.id)
          .maybeSingle();
        if (!prof?.auto_topup || !prof.auto_topup_pack || !prof.stripe_customer_id)
          return Response.json({ charged: false, reason: "off" });

        const { data: w } = await (supabaseAdmin as any).from("wallets").select("balance, held").eq("user_id", u.user.id).maybeSingle();
        const avail = Number(w?.balance ?? 0) - Number(w?.held ?? 0);
        if (avail >= Number(prof.auto_topup_threshold)) return Response.json({ charged: false, reason: "balance_ok" });

        // Don't double-charge: skip if a purchase landed in the last 10 minutes.
        const since = new Date(Date.now() - 10 * 60 * 1000).toISOString();
        const { data: recent } = await (supabaseAdmin as any)
          .from("credit_ledger").select("id").eq("user_id", u.user.id).eq("kind", "purchase").gte("created_at", since).limit(1);
        if (recent?.length) return Response.json({ charged: false, reason: "recent_purchase" });

        const { data: pack } = await (supabaseAdmin as any).from("credit_packs").select("*").eq("id", prof.auto_topup_pack).eq("active", true).maybeSingle();
        if (!pack) return Response.json({ charged: false, reason: "pack_gone" });

        // Find the customer's saved card.
        const pmRes = await fetch(`https://api.stripe.com/v1/payment_methods?customer=${prof.stripe_customer_id}&type=card&limit=1`, {
          headers: { authorization: `Bearer ${key}` },
        });
        const pm = (await pmRes.json()) as { data?: { id: string }[]; error?: { message: string } };
        const card = pm.data?.[0]?.id;
        if (!card) return Response.json({ charged: false, reason: "no_card" });

        const f = new URLSearchParams({
          amount: String(Math.round(Number(pack.price_usd) * 100)),
          currency: "usd",
          customer: prof.stripe_customer_id,
          payment_method: card,
          off_session: "true",
          confirm: "true",
          "metadata[user_id]": u.user.id,
          "metadata[pack]": pack.id,
          "metadata[credits]": String(pack.credits),
          "metadata[auto]": "1",
          description: `Sailor auto top-up: ${pack.credits} credits`,
        });
        const r = await fetch("https://api.stripe.com/v1/payment_intents", {
          method: "POST",
          headers: { authorization: `Bearer ${key}`, "content-type": "application/x-www-form-urlencoded" },
          body: f,
        });
        const pi = (await r.json()) as { status?: string; error?: { code?: string; message?: string } };
        if (!r.ok) {
          // Card declined off-session (e.g. needs authentication): turn auto top-up off so we don't hammer it.
          if (pi.error?.code === "authentication_required")
            await (supabaseAdmin as any).from("profiles").update({ auto_topup: false }).eq("id", u.user.id);
          return Response.json({ charged: false, reason: pi.error?.code ?? "failed" });
        }
        return Response.json({ charged: true, status: pi.status });
      },
    },
  },
});
