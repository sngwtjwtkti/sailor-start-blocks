import { VAPID_PUBLIC_KEY } from "@/lib/push";
import { sailorLogo } from "@/lib/sailor-logo";
import { withStoreLayer } from "@/lib/store-layer";
import { shopRuntime } from "@/lib/shop";
import { adsRuntime, adsSimulator, widenCsp } from "@/lib/ads";

// Shared by every public way to open a game: /play/:id, /g/:slug, slug.<root> and custom domains.

function pushScript(game: string) {
  return `<div id="sl-push" hidden style="position:fixed;left:10px;right:10px;top:calc(10px + env(safe-area-inset-top,0px));z-index:2147483647;max-width:420px;margin:0 auto;display:flex;gap:8px;align-items:center;padding:10px 12px;border-radius:14px;background:rgba(15,32,44,.92);color:#fff;font:500 14px/1.3 system-ui,-apple-system,sans-serif;box-shadow:0 4px 18px rgba(0,0,0,.3)"><span style="flex:1">Get notified about new levels and events?</span><button id="sl-yes" style="border:0;border-radius:10px;padding:8px 12px;font:600 13px system-ui;background:#fff;color:#0f202c">Yes</button><button id="sl-no" aria-label="No thanks" style="border:0;background:none;color:#fff;font:600 18px system-ui;padding:4px 6px">&times;</button></div>
<script>(function(){var G=${JSON.stringify(game)},K="sl-push:"+G;
if(!("serviceWorker" in navigator)||!("PushManager" in window)||!("Notification" in window))return;
try{if(localStorage.getItem(K)||Notification.permission==="denied")return}catch(e){}
function b64(s){s=s.replace(/-/g,"+").replace(/_/g,"/");s+="===".slice((s.length+3)%4);var r=atob(s),a=new Uint8Array(r.length);for(var i=0;i<r.length;i++)a[i]=r.charCodeAt(i);return a}
var box=document.getElementById("sl-push");function done(v){try{localStorage.setItem(K,v)}catch(e){}box.hidden=true}
setTimeout(function(){box.hidden=false},45000);
document.getElementById("sl-no").onclick=function(){done("no")};
document.getElementById("sl-yes").onclick=function(){done("yes");
  Notification.requestPermission().then(function(p){if(p!=="granted")return;
    return navigator.serviceWorker.register("/sw.js").then(function(){return navigator.serviceWorker.ready}).then(function(reg){
      return reg.pushManager.getSubscription().then(function(s){return s||reg.pushManager.subscribe({userVisibleOnly:true,applicationServerKey:b64(${JSON.stringify(VAPID_PUBLIC_KEY)})})});
    }).then(function(sub){return fetch("/api/public/push/subscribe",{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify({game:G,sub:sub.toJSON()})})});
  }).catch(function(){});
};})();</script>`;
}

const BADGE =
  `<a href="https://sailor.build/" target="_top" style="position:fixed;left:10px;bottom:calc(10px + env(safe-area-inset-bottom,0px));z-index:2147483647;display:flex;align-items:center;gap:6px;padding:7px 12px;border-radius:999px;background:rgba(15,32,44,.82);color:#fff;font:600 12px/1 system-ui,-apple-system,sans-serif;text-decoration:none;backdrop-filter:blur(6px);box-shadow:0 2px 10px rgba(0,0,0,.25)">${sailorLogo(18, "#fff", "#1b2f3c")} Made with Sailor</a>`;

export function notFound() {
  return new Response(
    '<!doctype html><meta name="viewport" content="width=device-width,initial-scale=1"><title>Game not found · Sailor</title><body style="font:16px system-ui;padding:32px;text-align:center"><h1>This game isn\'t shared</h1><p>The creator may have made it private.</p><p><a href="https://sailor.build/">Make your own game on Sailor</a></p>',
    { status: 404, headers: { "content-type": "text/html; charset=utf-8" } },
  );
}

/** Downloads a game bundle and returns it ready to play. Free games carry the Sailor badge. */
export async function serveGame(id: string, bundlePath: string, watermark: boolean, request?: Request) {
  const { gate } = await import("@/lib/paid-games.server");
  const blocked = await gate(id, request);
  if (blocked) return blocked;
  const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
  const file = await supabaseAdmin.storage.from("game-builds").download(bundlePath);
  if (file.error || !file.data) return notFound();
  let html = await file.data.text();
  // Play counts for the store: best-effort, never slows or breaks the game (does nothing until the store migration is applied).
  void Promise.resolve(supabaseAdmin.rpc("store_record_play" as never, { _game: id } as never)).then(() => undefined, () => undefined);
  if (bundlePath.endsWith("/godot.json")) {
    const { godotShell, parseManifest } = await import("@/lib/godot-shell");
    const m = parseManifest(html);
    if (!m) return notFound();
    html = godotShell(id, bundlePath, m);
  }
  html = html
    .replace(/connect-src ([^;"]*)/, "connect-src 'self' $1")
    .replace(/(http-equiv="Content-Security-Policy" content="[^"]*)/, "$1; worker-src 'self'")
    .replace("connect-src 'self' 'none'", "connect-src 'self'");
  html = withStoreLayer(html, { splash: !bundlePath.endsWith("/godot.json") });
  const { servingPublisher } = await import("@/lib/ads.server");
  const ads = await servingPublisher(id);
  if (ads?.publisher) html = widenCsp(html);
  const extra = (watermark ? BADGE : "") + pushScript(id) + (ads ? (ads.publisher ? adsRuntime(ads.publisher, ads.cfg, id) : adsSimulator(ads.cfg)) : "");
  const { readShop } = await import("@/lib/shop.server");
  const shop = await readShop(id).catch(() => null);
  const shopJs = shop?.items.length && process.env["STRIPE_SECRET_KEY"] ? shopRuntime(id, shop) : "";
  html = html.includes("</body>") ? html.replace("</body>", extra + shopJs + "</body>") : html + extra + shopJs;
  return new Response(html, {
    headers: {
      "content-type": "text/html; charset=utf-8",
      "cache-control": "no-store",
      "x-frame-options": "SAMEORIGIN",
    },
  });
}

/** Free address: <slug>.<root>. Paid: an active custom domain (no badge). */
export async function serveByHost(slug: string | null, domain: string | null, request?: Request) {
  const { supabaseAdmin } = await import("@/integrations/supabase/client.server");
  const { data } = await supabaseAdmin.rpc("public_game_by_host" as never, { _slug: slug, _domain: domain } as never);
  const row = (data as unknown as { id: string; bundle_path: string; watermark: boolean }[] | null)?.[0];
  if (!row) return notFound();
  return serveGame(row.id, row.bundle_path, row.watermark, request);
}

/** Decides whether a request's host belongs to a game instead of the Sailor app. */
export function gameHost(host: string): { slug: string | null; domain: string | null } | null {
  const h = host.toLowerCase().split(":")[0];
  if (!h || h === "localhost" || h === "sailor.build" || h === "www.sailor.build" || h.endsWith(".lovable.app") || h.endsWith(".lovableproject.com") || /^[\d.]+$/.test(h)) return null;
  const root = (process.env["SAILOR_ROOT_DOMAIN"] ?? "sailor.games").toLowerCase();
  if (root) {
    if (h === root || h === "www." + root || h === "domains." + root) return null;
    if (h.endsWith("." + root)) {
      const sub = h.slice(0, -root.length - 1);
      return sub.includes(".") ? null : { slug: sub, domain: null };
    }
  }
  return { slug: null, domain: h };
}
