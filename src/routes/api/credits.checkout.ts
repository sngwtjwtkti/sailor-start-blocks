import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";

// Creates a Stripe Checkout page for a credit pack, using the creator's own Stripe account.
const Body = z.object({ pack: z.string().max(40), origin: z.string().url().max(300), method: z.enum(['wallet','link','card']).default('card') });

export const Route = createFileRoute("/api/credits/checkout")({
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

        const origin = new URL(parsed.data.origin).origin;
        if(origin!==new URL(request.url).origin)return Response.json({error:'Please open checkout from Sailor.'},{status:400});
        const { data: prof } = await (supabaseAdmin as any).from("profiles").select("stripe_customer_id").eq("id", u.user.id).maybeSingle();
        const f = new URLSearchParams({
          mode: "payment",
          success_url: `${origin}/#/credits?paid=1`,
          cancel_url: `${origin}/#/credits`,
          client_reference_id: u.user.id,
          "metadata[user_id]": u.user.id,
          "metadata[pack]": p.id,
          "metadata[credits]": String(p.credits),
          "metadata[base_price_usd]": String(p.price_usd),
          "line_items[0][quantity]": "1",
          "line_items[0][price_data][currency]": "usd",
          "line_items[0][price_data][unit_amount]": String(Math.round(Number(p.price_usd) * 100)),
          "line_items[0][price_data][product_data][name]": `Sailor ${p.name}: ${p.credits} credits`,
          // Save the card so auto top-up can charge it later without the user present.
          "payment_intent_data[setup_future_usage]": "off_session",
          "payment_intent_data[metadata][user_id]": u.user.id,
          "payment_intent_data[metadata][pack]": p.id,
          "payment_intent_data[metadata][credits]": String(p.credits),
        });
        f.append('payment_method_types[]','card');if(parsed.data.method==='link')f.append('payment_method_types[]','link');
        // A real Stripe Customer is required to save the card for later automatic charges.
        if(!prof?.stripe_customer_id)f.set('customer_creation','always');
        if (prof?.stripe_customer_id) f.set("customer", prof.stripe_customer_id);
        else if (u.user.email) f.set("customer_email", u.user.email);
        const r = await fetch("https://api.stripe.com/v1/checkout/sessions", {
          method: "POST",
          headers: { authorization: `Bearer ${key}`, "content-type": "application/x-www-form-urlencoded" },
          body: f,
        });
        const s = (await r.json()) as { url?: string; error?: { message: string } };
        if (!r.ok || !s.url) return Response.json({ error: s.error?.message ?? "Could not open checkout" }, { status: 502 });
        return Response.json({ url: s.url });
      },
    },
  },
});
