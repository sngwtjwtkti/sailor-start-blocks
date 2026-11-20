import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";

// Creator earnings and payouts. Automatic payouts go through Stripe Connect Express:
// Stripe verifies identity and bank details on its own page and pays the creator.
// Manual details stay as a fallback, AES-GCM encrypted (ADS_ENC_KEY); only a mask is returned.
const Body = z.object({
  action: z.enum(["info", "save", "connect", "dashboard"]),
  method: z.enum(["paypal", "wise", "bank"]).optional(),
  account: z.string().trim().min(3).max(120).optional(),
  country: z.string().trim().min(2).max(56).optional(),
  name: z.string().trim().min(2).max(80).optional(),
  country_code: z.string().regex(/^[A-Z]{2}$/).optional(),
});
export const PAYOUT_MIN_CENTS = 2000;

function returnOrigin(request: Request) {
  const o = request.headers.get("origin") ?? "";
  try {
    const h = new URL(o).hostname;
    if (h === "sailor.build" || h === "www.sailor.build" || h.endsWith(".lovable.app") || h === "localhost") return new URL(o).origin;
  } catch { /* fall through */ }
  return "https://sailor.build";
}

export const Route = createFileRoute("/api/payouts")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        if (!token) return Response.json({ error: "Please sign in" }, { status: 401 });
        const p = Body.safeParse(await request.json().catch(() => null));
        if (!p.success) return Response.json({ error: "Please fill in every field" }, { status: 400 });
        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: u } = await supabaseAdmin.auth.getUser(token);
        if (!u.user) return Response.json({ error: "Please sign in again" }, { status: 401 });
        const owner = u.user.id;
        const { readJson, writeJson, earningsCents, stripe, sweepTransfers } = await import("@/lib/shop.server");
        const { encrypt } = await import("@/lib/ads.server");
        const path = `payouts/${owner}.json`;
        type Saved = { method?: string; country?: string; name?: string; mask?: string; box?: { iv: string; data: string }; connect?: string; connect_ready?: boolean };
        let saved = (await readJson<Saved>(path)) ?? {};
        const save = async () => writeJson(path, { ...saved, updated_at: new Date().toISOString() });
        const origin = returnOrigin(request);

        if (p.data.action === "save") {
          const { method, account, country, name } = p.data;
          if (!method || !account || !country || !name) return Response.json({ error: "Please fill in every field" }, { status: 400 });
          if (method !== "bank" && !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(account)) return Response.json({ error: "Enter the email of your account" }, { status: 400 });
          try {
            saved = { ...saved, method, country, name, mask: account.length > 6 ? account.slice(0, 2) + "•••" + account.slice(-4) : "•••", box: await encrypt(account) };
            await save();
          } catch { return Response.json({ error: "Could not save payout details" }, { status: 500 }); }
        }

        if (p.data.action === "connect") {
          try {
            if (!saved.connect) {
              const cc = p.data.country_code;
              if (!cc) return Response.json({ error: "Choose your country" }, { status: 400 });
              const f = new URLSearchParams({ type: "express", country: cc, "capabilities[transfers][requested]": "true", "metadata[sailor_user]": owner });
              if (u.user.email) f.set("email", u.user.email);
              if (cc !== "US") f.set("tos_acceptance[service_agreement]", "recipient");
              const a = await stripe("accounts", f, `sailor-connect-${owner}`);
              saved = { ...saved, connect: a.id, connect_ready: false };
              await save();
            }
            const link = await stripe("account_links", new URLSearchParams({
              account: saved.connect!, type: "account_onboarding",
              refresh_url: `${origin}/#/profile?payouts=retry`, return_url: `${origin}/#/profile?payouts=done`,
            }));
            return Response.json({ url: link.url });
          } catch (e) {
            const m = e instanceof Error ? e.message : "";
            return Response.json({ error: /connect|platform/i.test(m) ? "Automatic payouts are being switched on. Please try again soon." : "Could not open Stripe. Please try again." }, { status: 503 });
          }
        }

        if (p.data.action === "dashboard") {
          if (!saved.connect) return Response.json({ error: "Set up payouts first" }, { status: 400 });
          try { return Response.json({ url: (await stripe(`accounts/${saved.connect}/login_links`, new URLSearchParams())).url }); }
          catch { return Response.json({ error: "Finish setting up payouts first" }, { status: 400 }); }
        }

        let connect: { status: "none" | "pending" | "active"; due?: number } = { status: "none" };
        if (saved.connect) {
          try {
            const a = await stripe(`accounts/${saved.connect}`);
            const ready = !!a.payouts_enabled && a.capabilities?.transfers === "active";
            connect = { status: ready ? "active" : "pending", due: (a.requirements?.currently_due ?? []).length };
            if (ready !== !!saved.connect_ready) { saved.connect_ready = ready; await save().catch(() => {}); }
            if (ready) await sweepTransfers(owner, saved.connect).catch(() => {});
          } catch { connect = { status: "pending" }; }
        }
        const e = await earningsCents(owner);
        return Response.json({
          earned_cents: e.total, paid_cents: e.paid, sales: e.sales, min_cents: PAYOUT_MIN_CENTS, connect,
          payout: saved.mask ? { method: saved.method, country: saved.country, name: saved.name, mask: saved.mask } : null,
        });
      },
    },
  },
});
