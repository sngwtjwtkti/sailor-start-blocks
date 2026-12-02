import { createFileRoute } from "@tanstack/react-router";
import { usdPaymentAmount } from '@/lib/currency';

// Stripe tells us a payment succeeded; we verify Stripe's signature, then add the credits exactly once.
async function verify(body: string, header: string, secret: string) {
  const parts = Object.fromEntries(header.split(",").map((kv) => kv.split("=") as [string, string]));
  const t = parts["t"];
  const sigs = header.split(",").filter((x) => x.startsWith("v1=")).map((x) => x.slice(3));
  if (!t || !sigs.length || Math.abs(Date.now() / 1000 - Number(t)) > 600) return false;
  const k = await crypto.subtle.importKey("raw", new TextEncoder().encode(secret), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const mac = new Uint8Array(await crypto.subtle.sign("HMAC", k, new TextEncoder().encode(`${t}.${body}`)));
  const hex = Array.from(mac, (b) => b.toString(16).padStart(2, "0")).join("");
  return sigs.some((s) => s.length === hex.length && [...s].reduce((d, c, i) => d | (c.charCodeAt(0) ^ hex.charCodeAt(i)), 0) === 0);
}

export const Route = createFileRoute("/api/public/stripe/webhook")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const secret = process.env["STRIPE_WEBHOOK_SECRET"];
        if (!secret) return new Response("not configured", { status: 503 });
        const body = await request.text();
        if (!(await verify(body, request.headers.get("stripe-signature") ?? "", secret))) return new Response("bad signature", { status: 400 });
        const ev = JSON.parse(body) as { type: string; data: { object: any } };
        // Creator plan: each paid monthly invoice switches the plan on and grants 100 credits once.
        if (ev.type === "invoice.paid") {
          const inv = ev.data.object;
          const meta = inv.parent?.subscription_details?.metadata ?? inv.subscription_details?.metadata ?? {};
          if (meta.plan !== "creator" || !meta.user_id) return new Response("ok");
          const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
          const up = await (supabaseAdmin as any).from("profiles").update({ plan: "creator", ...(inv.customer ? { stripe_customer_id: String(inv.customer) } : {}) }).eq("id", meta.user_id);
          if (up.error) return new Response("retry", { status: 500 });
          const { error } = await (supabaseAdmin as any).rpc("grant_credits", {
            _user: meta.user_id, _credits: 100, _kind: "purchase", _ref: "stripe:" + inv.id,
            _price_usd: inv.currency === "usd" ? usdPaymentAmount(inv.currency, inv.amount_paid) : 0, _note: "Creator plan monthly credits",
          });
          if (error && !/duplicate|unique/i.test(error.message)) return new Response("retry", { status: 500 });
          return new Response("ok");
        }
        if (ev.type === "customer.subscription.deleted") {
          const sub = ev.data.object;
          if (sub.metadata?.plan === "creator" && sub.metadata?.user_id) {
            const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
            await (supabaseAdmin as any).from("profiles").update({ plan: "free" }).eq("id", sub.metadata.user_id);
          }
          return new Response("ok");
        }
        if (ev.type === "checkout.session.completed" || ev.type === "checkout.session.async_payment_succeeded") {
          const s = ev.data.object;
          if (s.mode === "subscription") return new Response("ok");
          if (s.metadata?.kind === "game_purchase") {
            try { await (await import("@/lib/paid-games.server")).fulfilGamePurchase(s.id); return new Response("ok"); } catch { return new Response("retry", { status: 500 }); }
          }
          if (s.payment_status !== "paid") return new Response("ok");
          const userId = s.metadata?.user_id, credits = Number(s.metadata?.credits);
          if (!userId || !(credits > 0)) return new Response("ok");
          const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
          let usd:number;
          if(s.currency==='usd')usd=usdPaymentAmount(s.currency,s.amount_total);
          else {usd=Number(s.metadata?.base_price_usd);if(!(usd>0))return new Response('Cannot reconcile payment currency',{status:500});}
          // Remember the Stripe customer so auto top-up can reuse their saved card.
          if (s.customer) await (supabaseAdmin as any).from("profiles").update({ stripe_customer_id: String(s.customer) }).eq("id", userId);
          const { error } = await (supabaseAdmin as any).rpc("grant_credits", {
            _user: userId, _credits: credits, _kind: "purchase", _ref: "stripe:" + s.id,
            _price_usd: usd, _note: "Credits bought",
          });
          if (error) return new Response("retry", { status: 500 });
          const details=s.presentment_details;
          const payment=await supabaseAdmin.from('credit_ledger').update({payment_currency:details?.presentment_currency||s.currency,payment_amount_minor:details?.presentment_amount??s.amount_total}).eq('ref','stripe:'+s.id);
          if(payment.error)return new Response('retry',{status:500});
        }
        // Bare PaymentIntents: auto top-ups (metadata.auto=1) and in-sheet pack purchases (metadata.pack).
        if (ev.type === "payment_intent.succeeded") {
          const pi = ev.data.object;
          const userId = pi.metadata?.user_id, credits = Number(pi.metadata?.credits);
          const auto = pi.metadata?.auto === "1", inSheet = !!pi.metadata?.pack;
          if (!userId || !(credits > 0) || (!auto && !inSheet)) return new Response("ok");
          if(pi.currency!=='usd')return new Response('Cannot reconcile payment currency',{status:500});
          const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
          const { error } = await (supabaseAdmin as any).rpc("grant_credits", {
            _user: userId, _credits: credits, _kind: "purchase", _ref: "stripe:" + pi.id,
            _price_usd: usdPaymentAmount(pi.currency,pi.amount), _note: auto ? "Auto top-up" : "Credits bought",
          });
          if (error && !/duplicate|unique/i.test(error.message)) return new Response("retry", { status: 500 });
          const payment=await supabaseAdmin.from('credit_ledger').update({payment_currency:pi.presentment_details?.presentment_currency||pi.currency,payment_amount_minor:pi.presentment_details?.presentment_amount??pi.amount}).eq('ref','stripe:'+pi.id);
          if(payment.error)return new Response('retry',{status:500});
        }
        return new Response("ok");
      },
    },
  },
});
