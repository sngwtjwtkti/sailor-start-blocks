import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";

// Creator earnings and payout details. Details are AES-GCM encrypted (ADS_ENC_KEY) in
// private Storage; only a masked version is ever returned.
const Body = z.object({
  action: z.enum(["info", "save"]),
  method: z.enum(["paypal", "wise", "bank"]).optional(),
  account: z.string().trim().min(3).max(120).optional(),
  country: z.string().trim().min(2).max(56).optional(),
  name: z.string().trim().min(2).max(80).optional(),
});
export const PAYOUT_MIN_CENTS = 2000;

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
        const { readJson, writeJson, earningsCents } = await import("@/lib/shop.server");
        const { encrypt } = await import("@/lib/ads.server");
        const path = `payouts/${u.user.id}.json`;
        type Saved = { method: string; country: string; name: string; mask: string; box: { iv: string; data: string } };
        let saved = await readJson<Saved>(path);
        if (p.data.action === "save") {
          const { method, account, country, name } = p.data;
          if (!method || !account || !country || !name) return Response.json({ error: "Please fill in every field" }, { status: 400 });
          if (method !== "bank" && !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(account)) return Response.json({ error: "Enter the email of your account" }, { status: 400 });
          try {
            saved = { method, country, name, mask: account.length > 6 ? account.slice(0, 2) + "•••" + account.slice(-4) : "•••", box: await encrypt(account) };
            await writeJson(path, { ...saved, updated_at: new Date().toISOString() });
          } catch { return Response.json({ error: "Could not save payout details" }, { status: 500 }); }
        }
        const e = await earningsCents(u.user.id);
        return Response.json({
          earned_cents: e.total, sales: e.sales, min_cents: PAYOUT_MIN_CENTS,
          payout: saved ? { method: saved.method, country: saved.country, name: saved.name, mask: saved.mask } : null,
        });
      },
    },
  },
});
