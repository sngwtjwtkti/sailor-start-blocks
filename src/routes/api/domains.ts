import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";
import { UUID_RE } from "@/lib/push";

// Creator controls for a game's address: free short name, and (paid) custom domain
// connected through Cloudflare for SaaS, which issues SSL automatically.
const Body = z.object({
  game: z.string().regex(UUID_RE),
  action: z.enum(["info", "slug", "connect", "verify", "remove"]),
  value: z.string().trim().toLowerCase().max(253).optional(),
});

// Calls go through the connected Cloudflare account (sailor.games zone).
const GATEWAY = (process.env["CONNECTOR_GATEWAY_BASE_URL"] ?? "https://connector-gateway.lovable.dev").replace(/\/$/, "") + "/cloudflare/client/v4";

async function cf(path: string, init?: RequestInit) {
  const lk = process.env["LOVABLE_API_KEY"], ck = process.env["CLOUDFLARE_API_KEY"];
  const zone = process.env["CF_ZONE_ID"] ?? "31810708c09173719e43eaf217674cc0";
  if (!lk || !ck) return null;
  const r = await fetch(`${GATEWAY}/zones/${zone}${path}`, {
    ...init,
    headers: { authorization: `Bearer ${lk}`, "x-connection-api-key": ck, "content-type": "application/json" },
  });
  const body = (await r.json().catch(() => ({ success: false, errors: [{ message: `Cloudflare ${r.status}` }] }))) as { success: boolean; errors?: { code?: number; message: string }[]; result?: Record<string, unknown> };
  if (!r.ok || !body.success) console.error(`Cloudflare ${path} failed [${r.status}]`, JSON.stringify(body.errors));
  if (r.status === 403 || body.errors?.some((e) => e.code === 10000))
    body.errors = [{ message: "Custom domains need one more Cloudflare permission (SSL and Certificates: Edit). The owner has been asked to add it." }];
  return body;
}

export const Route = createFileRoute("/api/domains")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        const token = (request.headers.get("authorization") ?? "").replace(/^Bearer\s+/i, "");
        if (!token) return Response.json({ error: "Please sign in" }, { status: 401 });
        const parsed = Body.safeParse(await request.json().catch(() => null));
        if (!parsed.success) return Response.json({ error: "Invalid request" }, { status: 400 });
        const { game, action, value } = parsed.data;

        const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
        const { data: u } = await supabaseAdmin.auth.getUser(token);
        if (!u.user) return Response.json({ error: "Please sign in again" }, { status: 401 });
        const { data: g } = await supabaseAdmin.from("games").select("*").eq("id", game).maybeSingle();
        const row = g as unknown as { owner_id: string; slug: string | null; custom_domain: string | null; domain_status: string; cf_hostname_id: string | null; is_public: boolean } | null;
        if (!row || row.owner_id !== u.user.id) return Response.json({ error: "Not your game" }, { status: 403 });
        const { data: prof } = await supabaseAdmin.from("profiles").select("plan").eq("id", u.user.id).maybeSingle();
        const paid = (prof?.plan ?? "free") !== "free";

        const root = process.env["SAILOR_ROOT_DOMAIN"] ?? "sailor.games";
        const cname = process.env["SAILOR_CNAME_TARGET"] ?? (root ? `domains.${root}` : "");
        const update = (patch: Record<string, unknown>) => supabaseAdmin.from("games").update(patch as never).eq("id", game);
        const info = (extra: Record<string, unknown> = {}) =>
          Response.json({ slug: row.slug, root, custom_domain: row.custom_domain, domain_status: row.domain_status, cname, paid, ...extra });

        if (action === "info") return info();

        if (action === "slug") {
          if (!value || !/^[a-z0-9]([a-z0-9-]{1,38}[a-z0-9])$/.test(value))
            return Response.json({ error: "Use 3-40 letters, numbers or dashes" }, { status: 400 });
          const r = await update({ slug: value });
          if (r.error) return Response.json({ error: /duplicate|unique/i.test(r.error.message) ? "That name is taken" : r.error.message }, { status: 400 });
          row.slug = value;
          return info();
        }

        if (action === "connect") {
          if (!paid) return Response.json({ error: "Custom domains are part of the paid plan" }, { status: 402 });
          if (!value || !/^([a-z0-9]([a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}$/.test(value) || (root && (value === root || value.endsWith("." + root))))
            return Response.json({ error: "Enter a domain like play.mygame.com" }, { status: 400 });
          if (row.cf_hostname_id) await cf(`/custom_hostnames/${row.cf_hostname_id}`, { method: "DELETE" });
          const res = await cf("/custom_hostnames", { method: "POST", body: JSON.stringify({ hostname: value, ssl: { method: "http", type: "dv" } }) });
          if (!res) return Response.json({ error: "Custom domains aren't switched on yet (Cloudflare not connected)" }, { status: 503 });
          if (!res.success) return Response.json({ error: res.errors?.[0]?.message ?? "Could not add domain" }, { status: 400 });
          const r = await update({ custom_domain: value, domain_status: "pending", cf_hostname_id: String(res.result?.["id"] ?? ""), is_public: true });
          if (r.error) return Response.json({ error: /duplicate|unique/i.test(r.error.message) ? "That domain is already used by another game" : r.error.message }, { status: 400 });
          row.custom_domain = value; row.domain_status = "pending";
          return info();
        }

        if (action === "verify") {
          if (!row.cf_hostname_id) return info();
          const res = await cf(`/custom_hostnames/${row.cf_hostname_id}`);
          if (!res?.success) return info({ detail: "Could not check right now" });
          const r = res.result as { status?: string; ssl?: { status?: string } };
          const live = r.status === "active" && r.ssl?.status === "active";
          const status = live ? "active" : "pending";
          if (status !== row.domain_status) { await update({ domain_status: status }); row.domain_status = status; }
          return info({ detail: live ? "Live" : `Waiting for DNS (${r.status ?? "pending"}, SSL ${r.ssl?.status ?? "pending"})` });
        }

        // remove
        if (row.cf_hostname_id) await cf(`/custom_hostnames/${row.cf_hostname_id}`, { method: "DELETE" });
        await update({ custom_domain: null, domain_status: "none", cf_hostname_id: null });
        row.custom_domain = null; row.domain_status = "none";
        return info();
      },
    },
  },
});
