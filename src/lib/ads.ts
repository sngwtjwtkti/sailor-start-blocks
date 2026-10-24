// Game ads: two modes. "sailor" runs on Sailor's own Google ad account (zero setup, Sailor pays creators their share).
// "byo" runs on the creator's own Google account, so revenue lands directly in their account.
// Both modes use Google's H5 Games Ads (adBreak) and expose one SailorAds API to every game.

export type AdMode = "off" | "sailor" | "byo";
export type AdConfig = { mode: AdMode; rewarded: boolean; interstitial: boolean; updated_at?: string };

export const AD_PUB_RE = /^ca-pub-\d{10,20}$/;
export const ADMOB_APP_RE = /^ca-app-pub-\d{10,20}~\d{6,12}$/;
export const SAILOR_CREATOR_SHARE = 0.7;

export function normalizePublisher(v: string): string | null {
  const s = v.trim().toLowerCase().replace(/^pub-/, "ca-pub-");
  return AD_PUB_RE.test(s) ? s : null;
}

export function maskPublisher(p: string): string {
  return p.length > 10 ? p.slice(0, 7) + "••••" + p.slice(-4) : "••••";
}

const GOOGLE = "https://pagead2.googlesyndication.com https://*.googlesyndication.com https://*.doubleclick.net https://*.google.com https://*.gstatic.com https://*.googleadservices.com https://adservice.google.com";

/** Widens the game's own CSP only for Google's ad domains. A second CSP tag would intersect, so the existing one is rewritten. */
export function widenCsp(html: string): string {
  return html.replace(/(http-equiv="Content-Security-Policy" content=")([^"]*)/, (_m, a: string, csp: string) => {
    const add = (name: string, extra: string) => {
      const re = new RegExp("(^|;\\s*)" + name + " ([^;]*)");
      if (re.test(csp)) csp = csp.replace(re, (_x, p: string, v: string) => p + name + " " + v.replace(/'none'\s*/, "").trim() + " " + extra);
      else csp += "; " + name + " " + extra;
    };
    add("script-src", GOOGLE);
    add("frame-src", GOOGLE);
    add("img-src", GOOGLE);
    add("connect-src", GOOGLE);
    return a + csp;
  });
}

/** Runtime injected into published games. Games call SailorAds.reward()/interstitial(); Kit's rewarded ads route here too. */
export function adsRuntime(publisher: string, cfg: AdConfig, game: string): string {
  const P = JSON.stringify(publisher), G = JSON.stringify(game);
  return `<script async data-ad-frequency-hint="90s" src="https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js?client=${encodeURIComponent(publisher)}" crossorigin="anonymous"></script>
<script>(function(){var P=${P},G=${G},R=${cfg.rewarded},I=${cfg.interstitial};
window.adsbygoogle=window.adsbygoogle||[];window.adBreak=window.adConfig=function(o){adsbygoogle.push(o)};var adBreak=window.adBreak,adConfig=window.adConfig;
try{adConfig({preloadAdBreaks:"on",sound:"on"})}catch(e){}
function pause(){try{if(window.Kit)Kit.paused=true}catch(e){}}function resume(){try{if(window.Kit)Kit.paused=false}catch(e){}}
function ping(kind){try{navigator.sendBeacon&&navigator.sendBeacon("/api/public/ads/event",JSON.stringify({game:G,kind:kind}))}catch(e){}}
var lastI=0;
window.SailorAds={
  available:true,
  reward:function(o){o=o||{};return new Promise(function(res){if(!R){res(false);return}var got=false;
    adBreak({type:"reward",name:o.placement||"reward",beforeAd:pause,afterAd:resume,
      beforeReward:function(show){show()},adViewed:function(){got=true;ping("reward");o.onReward&&o.onReward()},adDismissed:function(){o.onDismiss&&o.onDismiss()},
      adBreakDone:function(){resume();res(got)}})})},
  interstitial:function(o){o=o||{};return new Promise(function(res){if(!I||Date.now()-lastI<90000){res(false);return}lastI=Date.now();
    adBreak({type:"next",name:o.placement||"between",beforeAd:pause,afterAd:resume,adBreakDone:function(i){resume();if(i&&i.breakStatus==="viewed")ping("interstitial");res(true)}})})}
};
var N=window.SailorNative=window.SailorNative||{};if(!N.rewardedAd)N.rewardedAd=function(){return SailorAds.reward({})};
})();</script>`;
}

/** Stand-in used in Sailor's preview so creators can test ad moments without real ads or policy risk. */
export const ADS_PREVIEW_NOTE = "Real ads appear in your published game.";

/** Stand-in used while ads are on but Sailor's ad account is not approved yet: a short labelled test break, so reward buttons keep working. */
export function adsSimulator(cfg: AdConfig): string {
  return `<script>(function(){var R=${cfg.rewarded},I=${cfg.interstitial},lastI=0;
function pause(){try{if(window.Kit)Kit.paused=true}catch(e){}}function resume(){try{if(window.Kit)Kit.paused=false}catch(e){}}
function show(secs,cb){pause();var d=document.createElement("div");d.setAttribute("role","dialog");d.style.cssText="position:fixed;inset:0;z-index:2147483647;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:12px;background:rgba(8,16,24,.94);color:#fff;font:600 16px system-ui,sans-serif;text-align:center;padding:24px";
d.innerHTML='<div style="font-size:13px;opacity:.7">Test ad</div><div>Real ads start once Sailor Ads are approved</div><div id="sl-ad-t" style="font-size:28px"></div>';document.body.appendChild(d);
var t=secs,el=d.querySelector("#sl-ad-t");el.textContent=t;var iv=setInterval(function(){t--;el.textContent=t;if(t<=0){clearInterval(iv);d.remove();resume();cb()}},1000)}
window.SailorAds={available:true,test:true,
  reward:function(o){o=o||{};return new Promise(function(res){if(!R){res(false);return}show(3,function(){o.onReward&&o.onReward();res(true)})})},
  interstitial:function(){return new Promise(function(res){if(!I||Date.now()-lastI<90000){res(false);return}lastI=Date.now();show(2,function(){res(true)})})}};
var N=window.SailorNative=window.SailorNative||{};if(!N.rewardedAd)N.rewardedAd=function(){return SailorAds.reward({})};
})();</script>`;
}

/** ads.txt body: Google line per publisher plus partner lines (e.g. MonetizeMore/PubGuru) pasted by the owner. */
export function adsTxt(publishers: string[], extra = ""): string {
  const lines = [...new Set(publishers.filter((p) => AD_PUB_RE.test(p)))].map((p) => `google.com, ${p.replace(/^ca-/, "")}, DIRECT, f08c47fec0942fa0`);
  const partner = extra.split(/\r?\n|\\n/).map((l) => l.trim()).filter((l) => l && !/[<>]/.test(l));
  return [...lines, ...partner].join("\n") + "\n";
}
