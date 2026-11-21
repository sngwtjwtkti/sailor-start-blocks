import { sailorLogo } from "./sailor-logo";
// Phase 3: player page for Godot web games. The engine runtime is shared and immutable at
// /gx/engine/<hash>/index.*, the game's own data at /gx/<game>/<version>.pck.
export type GodotManifest = {
  kind: "godot"; v: 1; title?: string; orientation?: "landscape"; engine: string; pck: string;
  sizes: { pck: number; wasm: number };
  config?: { canvasResizePolicy?: number; focusCanvas?: boolean; args?: string[]; gdextensionLibs?: string[] };
};

export const ENGINE_FILE_RE = /^[0-9a-f]{16}$/;
export const ENGINE_FILES: Record<string, string> = {
  "index.wasm": "application/wasm",
  "index.js": "application/javascript; charset=utf-8",
  "index.audio.worklet.js": "application/javascript; charset=utf-8",
  "index.audio.position.worklet.js": "application/javascript; charset=utf-8",
};
export const IMMUTABLE = "public, max-age=31536000, immutable";

export function parseManifest(text: string): GodotManifest | null {
  try {
    const m = JSON.parse(text) as GodotManifest;
    if (m?.kind !== "godot" || !ENGINE_FILE_RE.test(m.engine) || typeof m.pck !== "string" || !m.sizes) return null;
    return m;
  } catch { return null; }
}

/** Version number from a bundle path like owner/game/v7/godot.json. */
export function versionOf(bundlePath: string): string | null {
  return /\/v(\d+)\/godot\.json$/.exec(bundlePath)?.[1] ?? null;
}

const esc = (s: string) => s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] ?? c);

export function godotShell(game: string, bundlePath: string, m: GodotManifest, privateFiles?: { executable: string; pck: string }): string {
  const ver = versionOf(bundlePath) ?? "0";
  const exe = privateFiles?.executable ?? `/gx/engine/${m.engine}/index`;
  const pck = privateFiles?.pck ?? `/gx/${game}/${ver}.pck`;
  const origins = privateFiles ? [...new Set([new URL(exe).origin, new URL(pck).origin])].join(' ') : '';
  const cfg = {
    executable: exe, mainPack: pck, args: m.config?.args ?? [], canvasResizePolicy: m.config?.canvasResizePolicy ?? 2,
    focusCanvas: m.config?.focusCanvas ?? true, gdextensionLibs: m.config?.gdextensionLibs ?? [],
    ensureCrossOriginIsolationHeaders: false, experimentalVK: false, serviceWorker: "",
    fileSizes: { [pck]: m.sizes.pck, [exe + ".wasm"]: m.sizes.wasm }, audioWorklet: false,
  };
  const title = esc(m.title || "Sailor game");
  return `<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no,viewport-fit=cover">
<meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self' ${origins} 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' data: blob:; connect-src 'self' ${origins}; worker-src 'self' blob:">
<title>${title}</title><link rel="preload" href="${exe}.wasm" as="fetch" type="application/wasm" crossorigin>
<style>html,body{margin:0;height:100%;background:#0f202c;overflow:hidden;touch-action:none;-webkit-user-select:none;user-select:none}
#canvas{display:block;position:fixed;inset:0;width:100%;height:100%;outline:none}
#sl-load{position:fixed;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:18px;background:radial-gradient(circle at 50% 35%,#1d4258,#0f202c 70%);color:#fff;font:600 16px/1.3 system-ui,-apple-system,sans-serif;transition:opacity .35s;z-index:5;padding:24px;text-align:center}
#sl-load h1{margin:0;font-size:22px;max-width:320px}#sl-bar{width:min(260px,70vw);height:8px;border-radius:99px;background:rgba(255,255,255,.15);overflow:hidden}
#sl-fill{height:100%;width:0;border-radius:99px;background:linear-gradient(90deg,#ffb347,#ff7a3d);transition:width .15s}
#sl-meta{font:500 13px system-ui;opacity:.75;min-height:1.3em}#sl-made{position:absolute;left:0;right:0;bottom:calc(22px + env(safe-area-inset-bottom,0px));display:flex;align-items:center;justify-content:center;gap:8px;font:600 13px system-ui;opacity:.85}#sl-boat{animation:b 2s ease-in-out infinite}@keyframes b{50%{transform:translateY(-6px) rotate(-4deg)}}
#sl-rot{display:none;position:fixed;inset:0;z-index:6;background:#0f202c;color:#fff;flex-direction:column;align-items:center;justify-content:center;gap:16px;font:600 17px system-ui;text-align:center;padding:24px}#sl-rot svg{animation:r 1.8s ease-in-out infinite}@keyframes r{50%{transform:rotate(-90deg)}}@media (orientation:portrait){.land #sl-rot{display:flex}}
#sl-load.err #sl-bar{display:none}#sl-load button{border:0;border-radius:12px;padding:10px 18px;font:600 14px system-ui;background:#fff;color:#0f202c}</style></head>
<body${m.orientation === "landscape" ? ' class="land"' : ""}><canvas id="canvas" tabindex="-1">Your browser does not support the canvas tag.</canvas>
<div id="sl-load" role="status" aria-live="polite"><h1>${title}</h1><div id="sl-bar"><div id="sl-fill"></div></div><div id="sl-meta">Loading…</div><div id="sl-made"><span id="sl-boat">${sailorLogo(22)}</span>Made with Sailor</div></div>
${m.orientation === "landscape" ? `<div id="sl-rot"><svg width="64" height="64" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.6" stroke-linecap="round"><rect x="7" y="2" width="10" height="20" rx="2"/><path d="M11 18h2"/></svg>Rotate your phone to play<small style="font-weight:500;opacity:.7">Tap to go full screen</small></div><script>(function(){function go(){var d=document.documentElement;try{var p=d.requestFullscreen&&d.requestFullscreen({navigationUI:"hide"});if(p&&p.then)p.then(function(){screen.orientation&&screen.orientation.lock&&screen.orientation.lock("landscape").catch(function(){})}).catch(function(){})}catch(e){}}document.addEventListener("pointerup",go,{once:true});})();</script>` : ""}<script src="${exe}.js"></script>
<script>(function(){var C=${JSON.stringify(cfg)},L=document.getElementById("sl-load"),F=document.getElementById("sl-fill"),M=document.getElementById("sl-meta");
// Godot 4.3 probes PWA registration even when disabled. Opaque editor frames must not acquire origin access.
if(window.origin==="null"){try{Object.defineProperty(navigator,"serviceWorker",{value:{getRegistration:function(){return Promise.resolve(undefined)}}})}catch(e){}}
function mb(n){return(n/1048576).toFixed(1)+" MB"}
function fail(t){L.className="err";M.textContent=t;var b=document.createElement("button");b.textContent="Try again";b.onclick=function(){location.reload()};L.appendChild(b)}
if(typeof Engine==="undefined")return fail("The game engine could not load. Check your connection.");
var miss=Engine.getMissingFeatures({threads:false});if(miss.length)return fail("This browser can't run the game: "+miss.join(", "));
new Engine(C).startGame({onProgress:function(c,t){if(t>0){F.style.width=Math.min(100,c/t*100)+"%";M.textContent=Math.round(c/t*100)+"% · "+mb(c)+" of "+mb(t)}else M.textContent=mb(c)}})
.then(function(){F.style.width="100%";L.style.opacity="0";setTimeout(function(){L.remove()},400)},function(e){fail("The game couldn't start. "+(e&&e.message||""))});})();</script>
</body></html>`;
}
