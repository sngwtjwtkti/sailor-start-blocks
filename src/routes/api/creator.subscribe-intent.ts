import { createFileRoute } from "@tanstack/react-router";

// Starts the monthly Creator plan without leaving Sailor: creates the Stripe
// subscription and returns the first invoice's PaymentIntent client secret so the
// in-app Payment Element can collect the payment. The webhook (invoice.paid)
// switches the plan on and grants the monthly credits.
export const Route = createFileRoute("/api/creator/subscribe-intent")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        if (!token) return Response.json({ error: "Please sign in" }, { status: 401 });
        const key = process.env["STRIPE_SECRET_KEY"];
        const usd = Number(process.env["CREATOR_MONTHLY_USD"] || 0);
        if (!key || !(usd > 0)) return Response.json({ error: "The Creator plan is not on sale yet" }, { status: 503 });

        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: u } = await supabaseAdmin.auth.getUser(token);
        if (!u.user) return Response.json({ error: "Please sign in again" }, { status: 401 });
        const { data: prof } = await (supabaseAdmin as any).from("profiles").select("plan,stripe_customer_id").eq("id", u.user.id).maybeSingle();
        if (prof?.plan && prof.plan !== "free") return Response.json({ error: "You already have the Creator plan" }, { status: 409 });

        const stripe = async (path: string, f: URLSearchParams) => {
          const r = await fetch(`https://api.stripe.com/v1/${path}`, {
            method: "POST",
            headers: { authorization: `Bearer ${key}`, "content-type": "application/x-www-form-urlencoded" },
            body: f,
          });
          const j = (await r.json()) as any;
          if (!r.ok) throw new Error(j.error?.message ?? "Stripe error");
          return j;
        };
        try {
          // A real customer is required so the subscription can renew off-session.
          let customer = prof?.stripe_customer_id as string | undefined;
          if (!customer) {
            const c = await stripe("customers", new URLSearchParams({
              ...(u.user.email ? { email: u.user.email } : {}),
              "metadata[user_id]": u.user.id,
            }));
            customer = c.id;
            await (supabaseAdmin as any).from("profiles").update({ stripe_customer_id: customer }).eq("id", u.user.id);
          }
          const price = await stripe("prices", new URLSearchParams({
            currency: "usd",
            unit_amount: String(Math.round(usd * 100)),
            "recurring[interval]": "month",
            "product_data[name]": "Sailor Creator plan",
          }));
          const sub = await stripe("subscriptions", new URLSearchParams({
            customer: customer!,
            "items[0][price]": price.id,
            payment_behavior: "default_incomplete",
            "payment_settings[save_default_payment_method]": "on_subscription",
            "metadata[user_id]": u.user.id,
            "metadata[plan]": "creator",
            "expand[]": "latest_invoice.payment_intent",
          }));
          const pi = sub.latest_invoice?.payment_intent;
          if (!pi?.client_secret) return Response.json({ error: "Could not start the subscription payment" }, { status: 502 });
          return Response.json({ client_secret: pi.client_secret, subscription: sub.id });
        } catch (e) {
          return Response.json({ error: e instanceof Error ? e.message : "Could not start the subscription" }, { status: 502 });
        }
      },
    },
  },
});
