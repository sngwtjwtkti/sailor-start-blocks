/* Sailor kit v1.0: shared services used by every genre runtime */
(function(){
"use strict";
var SPEC=window.__SPEC__,ART=window.__ART__||{};
var QA=!!window.__SAILOR_QA__;
var reduce=!!(window.matchMedia&&matchMedia("(prefers-reduced-motion: reduce)").matches);
var K={SPEC:SPEC,ART:ART,QA:QA,reduce:reduce,paused:false,root:null,toastHost:null};
window.Kit=K;

/* ---------- dom + art ---------- */
var el=K.el=function(tag,cls,text){var e=document.createElement(tag);if(cls)e.className=cls;if(text!=null)e.textContent=text;return e};
K.svg=function(id,cls){return '<svg viewBox="0 0 64 64" aria-hidden="true" class="'+(cls||"")+'">'+(ART[id]||ART.star||"")+"</svg>"};
var UI={
  gear:'<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>',
  back:'<path d="M15 5l-7 7 7 7"/>',
  x:'<path d="M6 6l12 12M18 6 6 18"/>',
  store:'<path d="M3 9l1.5-5h15L21 9M3 9v11h18V9M3 9h18M9 20v-6h6v6"/>',
  lock:'<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
  share:'<path d="M12 16V4M7 9l5-5 5 5M5 14v6h14v-6"/>',
  eye:'<path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>',
  rewind:'<path d="M11 6 4 12l7 6zM20 6l-7 6 7 6z"/>'
};
K.ui=function(n,cls){return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class="'+(cls||"")+'">'+UI[n]+"</svg>"};
K.star=function(on){return '<svg viewBox="0 0 24 24" aria-hidden="true" class="star'+(on?" on":"")+'"><path d="M12 2.5l2.9 6.2 6.8.8-5 4.7 1.3 6.8L12 17.6 6 21l1.3-6.8-5-4.7 6.8-.8z"/></svg>'};

/* ---------- numbers + random ---------- */
var SUF=["","K","M","B","T","Qa","Qi"];
K.fmt=function(n){if(!isFinite(n))return "∞";if(n<1000)return String(Math.floor(n));var e=Math.min(SUF.length-1,Math.floor(Math.log10(n)/3)),v=n/Math.pow(1000,e);return (v<10?(Math.floor(v*100)/100).toFixed(2):v<100?(Math.floor(v*10)/10).toFixed(1):String(Math.floor(v)))+SUF[e]};
K.rng=function(a){return function(){a|=0;a=a+0x6D2B79F5|0;var t=Math.imul(a^a>>>15,1|a);t=t+Math.imul(t^t>>>7,61|t)^t;return((t^t>>>14)>>>0)/4294967296}};
K.seed=function(){return (window.__SAILOR_SEED__!=null)?window.__SAILOR_SEED__:((Date.now()^(Math.random()*1e9))>>>0)};
K.shuffle=function(arr,rng){var a=arr.slice();for(var i=a.length-1;i>0;i--){var j=Math.floor(rng()*(i+1)),t=a[i];a[i]=a[j];a[j]=t}return a};

/* ---------- storage (falls back to memory inside sandboxed previews) ---------- */
var mem={};
K.store=function(key){
  return {
    get:function(){var raw=null;try{raw=window.localStorage.getItem(key)}catch(e){raw=mem[key]||null}if(!raw)return null;try{return JSON.parse(raw)}catch(e){return null}},
    set:function(o){var s=JSON.stringify(o);try{window.localStorage.setItem(key,s)}catch(e){mem[key]=s}},
    del:function(){try{window.localStorage.removeItem(key)}catch(e){}delete mem[key]}
  };
};

/* ---------- sound ---------- */
var AC=null,soundOn=true;
K.setSound=function(v){soundOn=!!v};K.soundOn=function(){return soundOn};
function actx(){if(!soundOn)return null;try{if(!AC){var C=window.AudioContext||window.webkitAudioContext;if(!C)return null;AC=new C()}if(AC.state==="suspended")AC.resume();return AC}catch(e){return null}}
function tone(f,d,w,v,type){var a=actx();if(!a)return;try{var t=a.currentTime+(w||0),o=a.createOscillator(),g=a.createGain();o.type=type||(SPEC.sound&&SPEC.sound.style==="retro"?"square":"sine");o.frequency.setValueAtTime(f,t);g.gain.setValueAtTime(.0001,t);g.gain.exponentialRampToValueAtTime((v||.08)*(o.type==="square"?.5:1),t+.01);g.gain.exponentialRampToValueAtTime(.0001,t+d);o.connect(g);g.connect(a.destination);o.start(t);o.stop(t+d+.02)}catch(e){}}
K.sound={
  tap:function(){tone(520+Math.random()*160,.08)},
  good:function(){tone(660,.08);tone(990,.12,.06)},
  bad:function(){tone(190,.16,0,.07)},
  win:function(){tone(523,.12);tone(659,.12,.1);tone(784,.22,.2)},
  lose:function(){tone(330,.14);tone(247,.24,.13)},
  pop:function(n){tone(440+Math.min(n||0,8)*55,.07)},
  flap:function(){tone(540,.05,0,.05)},
  coin:function(){tone(988,.06);tone(1318,.1,.05)},
  flip:function(){tone(700,.04,0,.05)}
};
if(SPEC.sound&&SPEC.sound.enabled===false)soundOn=false;

/* ---------- timing ---------- */
K.wait=function(ms){return new Promise(function(r){if(QA||ms<=0)r();else setTimeout(r,ms)})};
K.loop=function(fn){
  var last=performance.now(),stopped=false;
  function f(now){if(stopped)return;var dt=Math.min(.05,Math.max(0,(now-last)/1000));last=now;if(!K.paused&&!document.hidden)fn(dt);requestAnimationFrame(f)}
  requestAnimationFrame(f);return {stop:function(){stopped=true}};
};

/* ---------- native bridge: analytics, purchases, rewarded ads, haptics ---------- */
var Native=window.SailorNative||null;
K.bridge={
  track:function(ev,props){
    try{if(Native&&Native.track)Native.track(ev,props||{})}catch(e){}
    try{if(window.parent&&window.parent!==window)window.parent.postMessage({sailor:"track",game:SPEC.id,ev:ev,props:props||{}},"*")}catch(e){}
  },
  purchase:function(id){if(Native&&Native.purchase)return Promise.resolve(Native.purchase(id));return Promise.reject(new Error("preview"))},
  rewardedAd:function(){if(Native&&Native.rewardedAd)return Promise.resolve(Native.rewardedAd());return Promise.reject(new Error("preview"))},
  haptic:function(){try{if(Native&&Native.haptic)Native.haptic("light");else if(navigator.vibrate)navigator.vibrate(8)}catch(e){}}
};
K.share=function(text){
  if(navigator.share){navigator.share({title:SPEC.title,text:text}).catch(function(){});return true}
  return false;
};
K.watchAd=function(onReward,reason){
  K.bridge.rewardedAd().then(function(ok){if(ok===false)return;K.bridge.track("ad_reward",{reason:reason||""});onReward()},function(){K.toast("Ads run in the published app.")});
};

/* ---------- mount, toasts, modals ---------- */
K.mount=function(app){
  K.root=app;app.innerHTML="";
  var t=el("div","toasts");t.setAttribute("role","status");app.appendChild(t);K.toastHost=t;
};
var tq=[],tBusy=false;
K.toast=function(msg){tq.push(msg);if(tq.length>3)tq.shift();if(!tBusy)next()};
function next(){var m=tq.shift();if(m==null){tBusy=false;return}tBusy=true;var t=el("div","toast",m);K.toastHost.innerHTML="";K.toastHost.appendChild(t);setTimeout(function(){if(t.parentNode)t.parentNode.removeChild(t);next()},1900)}
var openM=null,onClose=null;
K.modal=function(o){
  K.closeModal();
  var scrim=el("div","scrim"),m=el("div","modal");m.setAttribute("role","dialog");m.setAttribute("aria-modal","true");m.setAttribute("aria-label",o.title);
  if(o.art){var a=el("div","art");a.innerHTML=K.svg(o.art);m.appendChild(a)}
  if(o.stars!=null){var s=el("div","stars");for(var i=0;i<3;i++)s.innerHTML+=K.star(i<o.stars);m.appendChild(s)}
  m.appendChild(el("h2",null,o.title));
  if(o.text)m.appendChild(el("p",null,o.text));
  if(o.big!=null)m.appendChild(el("div","big",o.big));
  if(o.body)m.appendChild(o.body);
  var acts=el("div","acts");
  (o.buttons||[]).forEach(function(b){var x=el("button","btn"+(b.ghost?" ghost":""),b.label);if(b.id)x.dataset.id=b.id;x.addEventListener("click",function(){if(!b.keep)K.closeModal();if(b.onClick)b.onClick()});acts.appendChild(x)});
  m.appendChild(acts);scrim.appendChild(m);K.root.appendChild(scrim);openM=scrim;
  var f=acts.querySelector("button");if(f)setTimeout(function(){try{f.focus({preventScroll:true})}catch(e){}},30);
  return scrim;
};
K.closeModal=function(){if(openM&&openM.parentNode)openM.parentNode.removeChild(openM);openM=null};
K.modalOpen=function(){return !!openM};

K.settings=function(o){
  var body=el("div"),row=el("div","setting");row.appendChild(el("span",null,"Sound"));
  var sw=el("button","switch");sw.setAttribute("role","switch");sw.setAttribute("aria-label","Sound");sw.setAttribute("aria-checked",soundOn?"true":"false");
  sw.addEventListener("click",function(){soundOn=!soundOn;sw.setAttribute("aria-checked",soundOn?"true":"false");if(o.onSound)o.onSound(soundOn)});
  row.appendChild(sw);body.appendChild(row);
  var btns=[{label:"Done"}];
  if(o.onReset)btns.push({label:"Reset progress",ghost:true,onClick:function(){
    K.modal({title:"Reset progress?",text:"This erases everything in "+SPEC.title+". It can't be undone.",buttons:[{label:"Keep playing"},{label:"Erase and restart",ghost:true,onClick:o.onReset}]});
  }});
  K.modal({title:"Settings",body:body,buttons:btns});
};
// IAP list. items: [{id,name,description,price,icon,grant:{type,amount}}]
K.storeModal=function(items,onGrant){
  var body=el("div","storelist");
  items.forEach(function(it){
    var b=el("button","storerow");b.dataset.iap=it.id;
    b.innerHTML='<span class="sr-ic">'+K.svg(it.icon||"gem")+'</span><span class="sr-main"><b></b><span></span></span><span class="sr-price"></span>';
    b.querySelector("b").textContent=it.name;b.querySelector(".sr-main span").textContent=it.description;b.querySelector(".sr-price").textContent=it.price;
    b.addEventListener("click",function(){
      K.bridge.track("iap_tap",{id:it.id});
      K.bridge.purchase(it.id).then(function(ok){if(ok===false)return;onGrant(it);K.sound.win();K.toast("Thanks! "+it.name+" added.")},function(){K.toast("Purchases work in the published app.")});
    });
    body.appendChild(b);
  });
  K.modal({title:SPEC.labelStore||"Store",body:body,buttons:[{label:"Close",ghost:true}]});
};

/* ---------- cloud: per-game players, saves and leaderboards ---------- */
// Every game has its own isolated player accounts. Offline/QA builds use an in-memory stand-in with the same API.
var API=window.__SAILOR_API__||null,online=!!(API&&API.url&&API.key&&API.game&&!QA);
var cred=K.store("sailor:player:"+(API&&API.game||SPEC.id)),me=cred.get(),joining=null;
var localSaves=K.store("sailor:cloud:"+(SPEC.id||"game")),localBoard={};
function rpc(fn,args){
  return fetch(API.url.replace(/\/$/,"")+"/rest/v1/rpc/"+fn,{method:"POST",headers:{"content-type":"application/json",apikey:API.key},body:JSON.stringify(args)})
    .then(function(r){return r.text().then(function(t){if(!r.ok)throw new Error(t||("HTTP "+r.status));return t?JSON.parse(t):null})});
}
function join(){
  if(me)return Promise.resolve(me);
  if(!joining)joining=rpc("kit_join",{_game:API.game,_name:null}).then(function(o){me={id:o.player,token:o.token,name:"Player"};cred.set(me);return me}).catch(function(e){joining=null;throw e});
  return joining;
}
function authed(fn,args){return join().then(function(p){var a={_game:API.game,_player:p.id,_token:p.token};for(var k in args)a[k]=args[k];return rpc(fn,a).catch(function(e){if(/bad player/.test(String(e))){me=null;cred.del();joining=null}throw e})})}
function memAll(){return localSaves.get()||{}}
K.auth={
  player:function(){if(!online)return Promise.resolve({id:"local",name:(me&&me.name)||"Player",guest:true});return join().then(function(p){return {id:p.id,name:p.name,guest:true}})},
  setName:function(name){name=String(name||"").slice(0,24);if(!online){me=me||{};me.name=name;return Promise.resolve()}return authed("kit_rename",{_name:name}).then(function(){me.name=name;cred.set(me)})}
};
K.db={
  get:function(key){if(!online)return Promise.resolve(memAll()[key]==null?null:memAll()[key]);return authed("kit_get",{_key:String(key)}).catch(function(){return memAll()[key]==null?null:memAll()[key]})},
  set:function(key,value){var all=memAll();all[key]=value;localSaves.set(all);if(!online)return Promise.resolve();return authed("kit_set",{_key:String(key),_value:value}).catch(function(){})},
  saveScore:function(score,board){board=board||"main";score=Number(score)||0;
    if(!online){var b=localBoard[board]=localBoard[board]||{best:0};b.best=Math.max(b.best,score);return Promise.resolve({best:b.best,rank:1})}
    return authed("kit_score",{_score:score,_board:board}).catch(function(){return {best:score,rank:null}})},
  leaderboard:function(o){o=o||{};var board=o.board||"main";
    if(!online){var b=localBoard[board];return Promise.resolve(b?[{name:(me&&me.name)||"You",score:b.best,me:true}]:[])}
    return rpc("kit_leaderboard",{_game:API.game,_board:board,_limit:o.limit||10}).then(function(rows){return (rows||[]).map(function(r){return {name:r.name,score:r.score,me:!!(me&&r.player===me.id)}})}).catch(function(){return []})}
};
K.db.getLeaderboard=K.db.leaderboard;
K.leaderboardModal=function(o){
  o=o||{};var body=el("div","lb");body.appendChild(el("p",null,"Loading…"));
  K.modal({title:o.title||"Leaderboard",body:body,buttons:[{label:"Close",ghost:true}]});
  K.db.leaderboard(o).then(function(rows){body.innerHTML="";if(!rows.length){body.appendChild(el("p",null,"No scores yet. Be the first!"));return}
    var ol=el("ol","lb-list");rows.forEach(function(r){var li=el("li",r.me?"me":null);li.appendChild(el("span",null,r.name));li.appendChild(el("b",null,K.fmt(r.score)));ol.appendChild(li)});body.appendChild(ol)});
};

/* ---------- QA hooks ---------- */
K.hooks=function(o){if(QA)window.__sailor=o};
})();
