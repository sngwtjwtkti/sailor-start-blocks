import { assetLinks, type AssetLinkRow } from "@/lib/assetlinks";

export async function assetLinksResponse(slug: string | null, domain: string | null) {
  const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
  const { data } = await supabaseAdmin.rpc("android_assetlinks" as never, { _slug: slug, _domain: domain } as never);
  const row = (data as unknown as AssetLinkRow[] | null)?.[0];
  return new Response(JSON.stringify(assetLinks(row)), {
    headers: { "content-type": "application/json", "cache-control": "public, max-age=300", "access-control-allow-origin": "*" },
  });
}
