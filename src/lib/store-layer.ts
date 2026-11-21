// Store-game polish added to every published Sailor game when it is served — no AI writes or prompts for it.
// Covers the "boot and first minute" items from the store-game checklist: branded splash, a loading bar
// that never freezes, rotating tips, a pointing-hand first-tap hint, tap haptics and a per-game favicon.

const esc = (s: string) => s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);

export function gameMeta(html: string) {
  const title = (html.match(/<title>([^<]*)<\/title>/i)?.[1] ?? "Game").trim() || "Game";
  const color = html.match(/name="theme-color" content="(#[0-9a-fA-F]{3,8})"/)?.[1] ?? "#0D0D0D";
  return { title, color };
}

/** A square icon made from the game's own colour and initial. */
export function faviconSvg(title: string, color: string) {
  const letter = esc((title.replace(/[^\p{L}\p{N}]/gu, "")[0] ?? "S").toUpperCase());
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="${color}"/><rect x="3" y="3" width="58" height="58" rx="12" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width="2"/><text x="32" y="44" text-anchor="middle" font-family="system-ui,-apple-system,Segoe UI,Roboto,sans-serif" font-weight="800" font-size="36" fill="#fff">${letter}</text></svg>`;
}

export function faviconTags(title: string, color: string) {
  const href = "data:image/svg+xml," + encodeURIComponent(faviconSvg(title, color));
  return `<link rel="icon" type="image/svg+xml" href="${href}"><link rel="apple-touch-icon" href="${href}">`;
}

export function storeLayer(title: string, color: string) {
  const t = JSON.stringify(title).replace(/</g, "\\u003c");
  return `<style>
#sl-splash{position:fixed;inset:0;z-index:2147483646;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:18px;background:${color};color:#fff;font:600 15px/1.3 system-ui,-apple-system,sans-serif;transition:opacity .35s;cursor:pointer}
#sl-splash.out{opacity:0;pointer-events:none}
#sl-splash .t{font-size:clamp(26px,8vw,44px);font-weight:800;letter-spacing:-.02em;text-align:center;padding:0 24px;animation:sl-pop .6s cubic-bezier(.2,1.6,.4,1) both}
#sl-splash .bar{width:min(240px,62vw);height:8px;border-radius:99px;background:rgba(255,255,255,.25);overflow:hidden}
#sl-splash .bar i{display:block;height:100%;width:8%;border-radius:inherit;background:#fff;transition:width .25s ease-out}
#sl-splash .tip{opacity:.8;font-weight:500;min-height:1.3em;text-align:center;padding:0 24px}
#sl-hand{position:fixed;z-index:2147483645;left:50%;top:62%;width:56px;height:56px;margin-left:-28px;pointer-events:none;animation:sl-tap 1.2s ease-in-out infinite;filter:drop-shadow(0 4px 8px rgba(0,0,0,.35))}
@keyframes sl-pop{from{transform:scale(.6);opacity:0}}
@keyframes sl-tap{0%,100%{transform:translateY(0) scale(1)}50%{transform:translateY(10px) scale(.88)}}
@media(prefers-reduced-motion:reduce){#sl-splash .t,#sl-hand{animation:none}}
</style>
<div id="sl-splash" role="status" aria-label="Loading"><div class="t">${esc(title)}</div><div class="bar"><i></i></div><div class="tip"></div></div>
<script>(function(){if(window.__SAILOR_QA__)return;var T=${t},s=document.getElementById("sl-splash");if(!s)return;
var bar=s.querySelector("i"),tip=s.querySelector(".tip"),p=8,loaded=document.readyState==="complete",start=Date.now(),gone=false;
var tips=["Tap to start playing","Tip: quick taps beat long holds","Tip: your progress saves automatically","Tip: beat your best score to climb the board"];var ti=0;tip.textContent=tips[0];
var tipTimer=setInterval(function(){ti=(ti+1)%tips.length;tip.textContent=tips[ti]},1400);
var tick=setInterval(function(){p+=loaded?(100-p)*.5:(92-p)*.08;bar.style.width=Math.min(100,p)+"%";if(loaded&&Date.now()-start>1500)hide()},120);
addEventListener("load",function(){loaded=true});
function hide(){if(gone)return;gone=true;clearInterval(tick);clearInterval(tipTimer);bar.style.width="100%";s.classList.add("out");setTimeout(function(){s.remove()},400);hint()}
s.addEventListener("click",hide);setTimeout(hide,6000);
function hint(){var k="sl-played:"+T;try{if(localStorage.getItem(k))return}catch(e){}
  var h=null,shown=setTimeout(function(){h=document.createElement("div");h.id="sl-hand";h.innerHTML='<svg viewBox="0 0 64 64"><path fill="#fff" stroke="#111" stroke-width="3" stroke-linejoin="round" d="M24 30V12a5 5 0 0 1 10 0v14l13 3a6 6 0 0 1 4.6 7l-2.4 13A10 10 0 0 1 39.4 57H31a10 10 0 0 1-8.1-4.2L13 39a5 5 0 0 1 7.4-6.6z"/></svg>';document.body.appendChild(h)},3500);
  addEventListener("pointerdown",function(){clearTimeout(shown);if(h)h.remove();try{localStorage.setItem(k,"1")}catch(e){}},{once:true,capture:true})}
document.addEventListener("pointerdown",function(e){var b=e.target&&e.target.closest&&e.target.closest("button,[role=button]");if(b&&navigator.vibrate)try{navigator.vibrate(8)}catch(x){}},{capture:true,passive:true});
})();</script>`;
}

/** Adds the favicon (unless the game has its own) and the store layer to a game page. */
export function withStoreLayer(html: string, opts: { splash?: boolean } = {}) {
  const { title, color } = gameMeta(html);
  if (!/rel=["']?(shortcut )?icon/i.test(html)) html = html.replace(/<\/head>/i, faviconTags(title, color) + "</head>");
  // Godot games already have their own loading screen; a second splash on top made two in a row.
  if (opts.splash === false) return html;
  const layer = storeLayer(title, color);
  return /<body[^>]*>/i.test(html) ? html.replace(/<body[^>]*>/i, (m) => m + layer) : layer + html;
}
