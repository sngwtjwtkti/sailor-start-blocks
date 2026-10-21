import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";

// Opens Stripe Checkout for the monthly Creator plan (USD).
const Body = z.object({ origin: z.string().url().max(300), method: z.enum(["wallet", "link", "card"]).default("card") });

export const Route = createFileRoute("/api/creator/subscribe")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        if (!token) return Response.json({ error: "Please sign in" }, { status: 401 });
        const parsed = Body.safeParse(await request.json().catch(() => null));
        if (!parsed.success) return Response.json({ error: "Invalid request" }, { status: 400 });
        const key = process.env["STRIPE_SECRET_KEY"];
        const usd = Number(process.env["CREATOR_MONTHLY_USD"] || 0);
        if (!key || !(usd > 0)) return Response.json({ error: "The Creator plan is not on sale yet" }, { status: 503 });
        const origin = new URL(parsed.data.origin).origin;
        if (origin !== new URL(request.url).origin) return Response.json({ error: "Please open checkout from Sailor." }, { status: 400 });

        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: u } = await supabaseAdmin.auth.getUser(token);
        if (!u.user) return Response.json({ error: "Please sign in again" }, { status: 401 });
        const { data: prof } = await (supabaseAdmin as any).from("profiles").select("plan,stripe_customer_id").eq("id", u.user.id).maybeSingle();
        if (prof?.plan && prof.plan !== "free") return Response.json({ error: "You already have the Creator plan" }, { status: 409 });

        const f = new URLSearchParams({
          mode: "subscription",
          success_url: `${origin}/#/profile?creator=1`,
          cancel_url: `${origin}/#/profile`,
          client_reference_id: u.user.id,
          "metadata[user_id]": u.user.id,
          "metadata[plan]": "creator",
          "subscription_data[metadata][user_id]": u.user.id,
          "subscription_data[metadata][plan]": "creator",
          "line_items[0][quantity]": "1",
          "line_items[0][price_data][currency]": "usd",
          "line_items[0][price_data][unit_amount]": String(Math.round(usd * 100)),
          "line_items[0][price_data][recurring][interval]": "month",
          "line_items[0][price_data][product_data][name]": "Sailor Creator plan",
        });
        f.append("payment_method_types[]", "card");
        if (parsed.data.method === "link") f.append("payment_method_types[]", "link");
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
