import { createFileRoute } from "@tanstack/react-router";

// Starts the monthly Creator plan without leaving Sailor: creates the Stripe
// subscription and returns a client secret the in-app Payment Element can confirm.
// Newer Stripe API versions put the secret on the invoice's confirmation_secret,
// older ones on the invoice's PaymentIntent — both are expanded and either works.
// The webhook (invoice.paid) switches the plan on and grants the monthly credits.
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

        const stripe = async (path: string, f?: URLSearchParams | null, method?: string) => {
          const r = await fetch(`https://api.stripe.com/v1/${path}`, {
            method: method ?? (f ? "POST" : "GET"),
            headers: { authorization: `Bearer ${key}`, ...(f ? { "content-type": "application/x-www-form-urlencoded" } : {}) },
            body: f ?? null,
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
          // Retries must not pile up abandoned incomplete subscriptions.
          const stale = await stripe(`subscriptions?customer=${customer}&status=incomplete&limit=10`);
          for (const old of stale.data ?? []) {
            await stripe(`subscriptions/${old.id}`, null, "DELETE").catch(() => {});
          }
          // Reuse the plan's price across calls instead of creating a new one every time.
          let priceId: string | undefined;
          const existing = await stripe("prices?lookup_keys[]=sailor_creator_monthly&active=true&limit=1");
          priceId = existing.data?.[0]?.id;
          if (!priceId) {
            const price = await stripe("prices", new URLSearchParams({
              currency: "usd",
              unit_amount: String(Math.round(usd * 100)),
              "recurring[interval]": "month",
              "product_data[name]": "Sailor Creator plan",
              lookup_key: "sailor_creator_monthly",
            }));
            priceId = price.id;
          }
          if (!priceId) throw new Error("Could not set up the plan price");
          const sub = await stripe("subscriptions", new URLSearchParams({
            customer: customer!,
            "items[0][price]": priceId,
            payment_behavior: "default_incomplete",
            "payment_settings[save_default_payment_method]": "on_subscription",
            "metadata[user_id]": u.user.id,
            "metadata[plan]": "creator",
            "expand[]": "latest_invoice.confirmation_secret",
          }));
          const invoice = sub.latest_invoice;
          let secret: string | undefined = invoice?.confirmation_secret?.client_secret;
          if (!secret && invoice?.id) {
            // Older API versions: the invoice carries a PaymentIntent instead.
            const inv = await stripe(`invoices/${invoice.id}?expand[]=payment_intent`);
            secret = inv.payment_intent?.client_secret;
          }
          if (!secret) return Response.json({ error: "Could not start the subscription payment" }, { status: 502 });
          return Response.json({ client_secret: secret, subscription: sub.id });
        } catch (e) {
          return Response.json({ error: e instanceof Error ? e.message : "Could not start the subscription" }, { status: 502 });
        }
      },
    },
  },
});
