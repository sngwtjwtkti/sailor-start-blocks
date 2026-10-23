import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";

// Creates a PaymentIntent for a credit pack so the buyer pays inside Sailor
// (Apple Pay / Google Pay / Link / card via Stripe Payment Element). Credits are
// granted by the Stripe webhook on payment_intent.succeeded.
const Body = z.object({ pack: z.string().max(40) });

export const Route = createFileRoute("/api/credits/intent")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        if (!token) return Response.json({ error: "Please sign in" }, { status: 401 });
        const parsed = Body.safeParse(await request.json().catch(() => null));
        if (!parsed.success) return Response.json({ error: "Invalid request" }, { status: 400 });
        const key = process.env["STRIPE_SECRET_KEY"];
        if (!key) return Response.json({ error: "Payments are not set up yet" }, { status: 503 });

        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: u } = await supabaseAdmin.auth.getUser(token);
        if (!u.user) return Response.json({ error: "Please sign in again" }, { status: 401 });
        const { data: p } = await (supabaseAdmin as any).from("credit_packs").select("*").eq("id", parsed.data.pack).eq("active", true).maybeSingle();
        if (!p) return Response.json({ error: "That pack is not available" }, { status: 404 });
        const { data: prof } = await (supabaseAdmin as any).from("profiles").select("stripe_customer_id").eq("id", u.user.id).maybeSingle();

        const f = new URLSearchParams({
          amount: String(Math.round(Number(p.price_usd) * 100)),
          currency: "usd",
          "automatic_payment_methods[enabled]": "true",
          // Save the card so auto top-up can charge it later without the user present.
          setup_future_usage: "off_session",
          "metadata[user_id]": u.user.id,
          "metadata[pack]": p.id,
          "metadata[credits]": String(p.credits),
          "metadata[base_price_usd]": String(p.price_usd),
          description: `Sailor ${p.name}: ${p.credits} credits`,
        });
        if (prof?.stripe_customer_id) f.set("customer", prof.stripe_customer_id);
        const r = await fetch("https://api.stripe.com/v1/payment_intents", {
          method: "POST",
          headers: { authorization: `Bearer ${key}`, "content-type": "application/x-www-form-urlencoded" },
          body: f,
        });
        const pi = (await r.json()) as { client_secret?: string; customer?: string; error?: { message: string } };
        if (!r.ok || !pi.client_secret) return Response.json({ error: pi.error?.message ?? "Could not start the payment" }, { status: 502 });
        // Remember the Stripe customer so auto top-up can reuse their saved card.
        if (pi.customer && !prof?.stripe_customer_id) {
          await (supabaseAdmin as any).from("profiles").update({ stripe_customer_id: String(pi.customer) }).eq("id", u.user.id);
        }
        return Response.json({ client_secret: pi.client_secret });
      },
    },
  },
});
