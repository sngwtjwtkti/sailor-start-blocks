// Sailor Shop: one in-game purchase API for every game. Web purchases go through
// Stripe Checkout (cards, Apple Pay, Google Pay and local methods Stripe offers in
// the buyer's country). Creators earn SHOP_CREATOR_SHARE of each sale.

export const SHOP_CREATOR_SHARE = 0.8;
export const SHOP_MIN_USD = 0.5;
export const SHOP_MAX_USD = 99.99;
export const SHOP_MAX_ITEMS = 30;

export type ShopItem = { id: string; name: string; priceUsd: number; kind: "once" | "repeat" };
export type ShopCatalog = { items: ShopItem[] };

const ID = /^[a-z0-9][a-z0-9_-]{0,39}$/;

/** Returns a clean catalog or an error a non-technical creator can understand. */
export function validateCatalog(raw: unknown): { ok: true; catalog: ShopCatalog } | { ok: false; error: string } {
  const items = (raw as { items?: unknown })?.items;
  if (!Array.isArray(items)) return { ok: false, error: "Add at least one item" };
  if (items.length > SHOP_MAX_ITEMS) return { ok: false, error: `A shop can have up to ${SHOP_MAX_ITEMS} items` };
  const seen = new Set<string>();
  const out: ShopItem[] = [];
  for (const it of items as { name?: unknown; id?: unknown; priceUsd?: unknown; kind?: unknown }[]) {
    const name = String(it?.name ?? "").trim().slice(0, 60);
    const id = String(it?.id ?? name).trim().toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "").slice(0, 40);
    const price = Math.round(Number(it?.priceUsd) * 100) / 100;
    if (!name) return { ok: false, error: "Every item needs a name" };
    if (!ID.test(id)) return { ok: false, error: `“${name}” needs a simpler name` };
    if (seen.has(id)) return { ok: false, error: `Two items are called “${name}”` };
    if (!(price >= SHOP_MIN_USD && price <= SHOP_MAX_USD)) return { ok: false, error: `Prices must be between $${SHOP_MIN_USD.toFixed(2)} and $${SHOP_MAX_USD}` };
    seen.add(id);
    out.push({ id, name, priceUsd: price, kind: it?.kind === "repeat" ? "repeat" : "once" });
  }
  return { ok: true, catalog: { items: out } };
}

/** Creator's share of one sale in cents, after Stripe's fee estimate and Sailor's share. */
export function creatorEarningCents(priceUsd: number) {
  const cents = Math.round(priceUsd * 100);
  const fee = Math.round(cents * 0.029) + 30;
  return Math.max(0, Math.floor((cents - fee) * SHOP_CREATOR_SHARE));
}

/** Runtime injected into published games: SailorShop.items/buy/has/count/restore. */
export function shopRuntime(game: string, catalog: ShopCatalog) {
  return `<script>(function(){var G=${JSON.stringify(game)},ITEMS=${JSON.stringify(catalog.items)},K="sl-shop:"+G,own={},ls=[];
function buyer(){try{var b=localStorage.getItem(K+":buyer");if(!b){b=(crypto.randomUUID?crypto.randomUUID():String(Date.now())+Math.random()).replace(/[^a-z0-9-]/gi,"");localStorage.setItem(K+":buyer",b)}return b}catch(e){return "anon"}}
function emit(){ls.forEach(function(f){try{f(own)}catch(e){}})}
function load(){return fetch("/api/public/shop/owned?game="+G+"&buyer="+buyer()).then(function(r){return r.json()}).then(function(o){own=o.owned||{};emit();return own}).catch(function(){return own})}
var S=window.SailorShop={items:ITEMS,
 has:function(id){return (own[id]||0)>0},count:function(id){return own[id]||0},
 onChange:function(f){ls.push(f)},restore:load,
 buy:function(id){var it=ITEMS.filter(function(i){return i.id===id})[0];if(!it)return Promise.reject(new Error("Unknown item"));
  if(window.getDigitalGoodsService&&window.PaymentRequest)return playBuy(it).catch(function(e){if(e&&e.sailorFallback)return webBuy(id);throw e});
  return webBuy(id)}};
function webBuy(id){return fetch("/api/public/shop/checkout",{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify({game:G,item:id,buyer:buyer(),back:location.href.split("#")[0].split("?")[0]})})
  .then(function(r){return r.json()}).then(function(o){if(!o.url)throw new Error(o.error||"Shop unavailable");(window.top||window).location.href=o.url;return new Promise(function(){})})}
var PLAY="https://play.google.com/billing";
function playBuy(it){return window.getDigitalGoodsService(PLAY).catch(function(){var e=new Error("no play");e.sailorFallback=true;throw e}).then(function(svc){if(!svc){var e=new Error("no play");e.sailorFallback=true;throw e}
  var pr=new PaymentRequest([{supportedMethods:PLAY,data:{sku:it.id}}],{total:{label:"Total",amount:{currency:"USD",value:"0"}}});
  return pr.show().then(function(res){var t=res.details&&res.details.purchaseToken;
    return fetch("/api/public/shop/play",{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify({game:G,item:it.id,buyer:buyer(),token:t})}).then(function(r){return r.json().then(function(o){
      if(!r.ok){res.complete("fail");throw new Error(o.error||"Purchase not confirmed")}
      res.complete("success");if(it.kind==="repeat"&&svc.consume)svc.consume(t).catch(function(){});
      own=o.owned||own;emit();if(o.bought)window.dispatchEvent(new CustomEvent("sailorshop:bought",{detail:o.bought}));return own})})})})}
var q=new URLSearchParams(location.search),sid=q.get("sl_shop");
if(sid){history.replaceState(null,"",location.pathname);fetch("/api/public/shop/owned?game="+G+"&buyer="+buyer()+"&session="+encodeURIComponent(sid)).then(function(r){return r.json()}).then(function(o){own=o.owned||{};emit();if(o.bought)window.dispatchEvent(new CustomEvent("sailorshop:bought",{detail:o.bought}))}).catch(load)}else load();
})();</script>`;
}

/** Preview stand-in: buying just grants the item locally, no money moves. */
export function shopSimulator(catalog: ShopCatalog) {
  return `<script>(function(){var own={},ls=[];window.SailorShop={items:${JSON.stringify(catalog.items)},has:function(i){return (own[i]||0)>0},count:function(i){return own[i]||0},onChange:function(f){ls.push(f)},restore:function(){return Promise.resolve(own)},
buy:function(id){var ok=confirm("Test purchase — no money is charged. Buy "+id+"?");if(!ok)return Promise.reject(new Error("Cancelled"));own[id]=(own[id]||0)+1;ls.forEach(function(f){f(own)});window.dispatchEvent(new CustomEvent("sailorshop:bought",{detail:id}));return Promise.resolve(own)}}})();</script>`;
}
