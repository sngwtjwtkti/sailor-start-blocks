/* Sailor idle-tycoon runtime v1.0 — consumes window.__SPEC__ and window.__ART__ */
(function(){
"use strict";
var SPEC=window.__SPEC__,ART=window.__ART__||{};
var QA=!!window.__SAILOR_QA__||/[?&]qa=1/.test(location.search);
var reduce=!!(window.matchMedia&&matchMedia("(prefers-reduced-motion: reduce)").matches);
var L=SPEC.labels||{};
var CUR=SPEC.theme.currency;

/* ---------- storage (falls back to memory in sandboxed previews) ---------- */
var mem={};
var Store={
  get:function(k){try{return window.localStorage.getItem(k)}catch(e){return mem[k]||null}},
  set:function(k,v){try{window.localStorage.setItem(k,v)}catch(e){mem[k]=v}},
  del:function(k){try{window.localStorage.removeItem(k)}catch(e){}delete mem[k]}
};
var KEY="sailor:"+SPEC.id;

/* ---------- helpers ---------- */
function el(tag,cls,text){var e=document.createElement(tag);if(cls)e.className=cls;if(text!=null)e.textContent=text;return e}
function svg(id,cls){return '<svg viewBox="0 0 64 64" aria-hidden="true" class="'+(cls||"")+'">'+(ART[id]||ART.star||"")+"</svg>"}
var SUF=["","K","M","B","T","Qa","Qi","Sx","Sp","Oc","No","Dc"];
function fmt(n){
  if(!isFinite(n))return "∞";
  if(n<0)return "-"+fmt(-n);
  if(n<1000)return String(Math.floor(n));
  var e=Math.floor(Math.log10(n)/3);
  if(e>=SUF.length)return n.toExponential(2).replace("+","");
  var v=n/Math.pow(1000,e),s=v<10?(Math.floor(v*100)/100).toFixed(2):v<100?(Math.floor(v*10)/10).toFixed(1):String(Math.floor(v));
  return s+SUF[e];
}
function fmtRate(n){if(n>0&&n<100)return String(Math.round(n*10)/10);return fmt(n)}
var GEAR='<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/></svg>';

/* ---------- native bridge (Capacitor + RevenueCat + analytics plug in here) ---------- */
var Native=window.SailorNative||null;
var Bridge={
  track:function(ev,props){
    try{if(Native&&Native.track)Native.track(ev,props||{})}catch(e){}
    try{if(window.parent&&window.parent!==window)window.parent.postMessage({sailor:"track",game:SPEC.id,ev:ev,props:props||{}},"*")}catch(e){}
  },
  purchase:function(id){if(Native&&Native.purchase)return Promise.resolve(Native.purchase(id));return Promise.reject(new Error("preview"))},
  rewardedAd:function(){if(Native&&Native.rewardedAd)return Promise.resolve(Native.rewardedAd());return Promise.reject(new Error("preview"))},
  haptic:function(){try{if(Native&&Native.haptic)Native.haptic("light");else if(navigator.vibrate)navigator.vibrate(8)}catch(e){}}
};

/* ---------- state ---------- */
function fresh(){
  var o={v:1,coins:0,total:0,lifetime:0,owned:{},bought:{},points:0,resets:0,lastSeen:Date.now(),lastDaily:0,tut:0,sound:true,ms:{},taps:0,boostUntil:0,created:Date.now()};
  SPEC.generators.forEach(function(g){o.owned[g.id]=0});
  return o;
}
function load(){
  var o=fresh(),raw=Store.get(KEY);
  if(raw){try{var p=JSON.parse(raw);for(var k in p)if(Object.prototype.hasOwnProperty.call(p,k))o[k]=p[k]}catch(e){}}
  SPEC.generators.forEach(function(g){if(typeof o.owned[g.id]!=="number"||!isFinite(o.owned[g.id])||o.owned[g.id]<0)o.owned[g.id]=0});
  ["coins","total","lifetime","points"].forEach(function(k){if(typeof o[k]!=="number"||!isFinite(o[k])||o[k]<0)o[k]=0});
  if(!o.bought||typeof o.bought!=="object")o.bought={};
  if(!o.ms||typeof o.ms!=="object")o.ms={};
  return o;
}
var S=load();
var isNew=!Store.get(KEY);
var frozen=false;
function save(){if(frozen)return;S.lastSeen=Date.now();Store.set(KEY,JSON.stringify(S))}

/* ---------- economy ---------- */
var G={},GI={};SPEC.generators.forEach(function(g,i){G[g.id]=g;GI[g.id]=i});
var P=SPEC.prestige&&SPEC.prestige.enabled?SPEC.prestige:null;
function prestigeMult(){return P?1+S.points*P.bonusPerPoint:1}
function boost(){return S.boostUntil>Date.now()?2:1}
function upMult(target){
  var m=1;
  for(var i=0;i<SPEC.upgrades.length;i++){var u=SPEC.upgrades[i];if(S.bought[u.id]&&(u.target===target||(u.target==="all"&&target!=="tap")))m*=u.multiplier}
  return m;
}
function genRate(g){return g.baseRate*S.owned[g.id]*upMult(g.id)*prestigeMult()*boost()}
function rate(){var r=0;for(var i=0;i<SPEC.generators.length;i++)r+=genRate(SPEC.generators[i]);return r}
function tapValue(){return SPEC.tap.base*upMult("tap")*prestigeMult()*boost()+rate()*(SPEC.tap.rateShare||0)}
function costOf(g,n){var r=g.costGrowth,c=g.baseCost*Math.pow(r,S.owned[g.id]);return c*(Math.pow(r,n)-1)/(r-1)}
function maxBuy(g){
  var r=g.costGrowth,c=g.baseCost*Math.pow(r,S.owned[g.id]);
  if(S.coins<c)return 0;
  var n=Math.floor(Math.log(S.coins*(r-1)/c+1)/Math.log(r));
  while(n>1&&costOf(g,n)>S.coins)n--;
  return Math.max(1,n);
}
var mode="1";
function buyCount(g){return mode==="max"?Math.max(1,maxBuy(g)):mode==="10"?10:1}
function prestigeGain(){if(!P||S.total<P.threshold)return 0;return Math.floor(Math.sqrt(S.total/P.threshold))}
function earn(x){if(!(x>0)||!isFinite(x))return;S.coins+=x;S.total+=x;S.lifetime+=x}

/* ---------- audio ---------- */
var AC=null;
function audio(){if(!S.sound)return null;try{if(!AC){var C=window.AudioContext||window.webkitAudioContext;if(!C)return null;AC=new C()}if(AC.state==="suspended")AC.resume();return AC}catch(e){return null}}
function tone(freq,dur,when,vol){
  var a=audio();if(!a)return;
  try{
    var t=a.currentTime+(when||0),o=a.createOscillator(),g=a.createGain();
    o.type=SPEC.sound&&SPEC.sound.style==="retro"?"square":"sine";
    o.frequency.setValueAtTime(freq,t);
    g.gain.setValueAtTime(0.0001,t);g.gain.exponentialRampToValueAtTime((vol||0.08)*(o.type==="square"?.5:1),t+0.01);g.gain.exponentialRampToValueAtTime(0.0001,t+dur);
    o.connect(g);g.connect(a.destination);o.start(t);o.stop(t+dur+0.02);
  }catch(e){}
}
var Sound={
  tap:function(){if(window.Feel)Feel.sfx("tap");else tone(520+Math.random()*180,.09)},
  buy:function(){if(window.Feel)Feel.sfx("pickup");else{tone(660,.08);tone(990,.12,.06)}},
  win:function(){if(window.Feel)Feel.sfx("success");else{tone(523,.12);tone(659,.12,.1);tone(784,.2,.2)}},
  no:function(){if(window.Feel)Feel.sfx("error");else tone(180,.12,0,.06)}
};
if(SPEC.sound&&SPEC.sound.enabled===false)S.sound=false;
if(window.Feel)Kit.setSound(S.sound);

/* ---------- DOM ---------- */
var app=document.getElementById("app");
app.innerHTML="";
var top=el("header","top"),title=el("h1","title",SPEC.title),boostChip=null;
var gear=el("button","iconbtn");gear.setAttribute("aria-label","Settings");gear.innerHTML=GEAR;
top.appendChild(title);
var RA=SPEC.monetization&&SPEC.monetization.rewardedAd&&SPEC.monetization.rewardedAd.enabled;
top.appendChild(gear);
var wallet=el("div","wallet"),amount=el("div","amount");amount.innerHTML=svg(CUR.icon,"cur");
var coinsEl=el("span","coins","0");amount.appendChild(coinsEl);
var rateEl=el("div","rate"),ptsEl=el("div","points");
wallet.appendChild(amount);wallet.appendChild(rateEl);
if(RA){boostChip=el("button","chip boost");boostChip.innerHTML=svg("bolt")+"<span>2× boost</span>"}
var ptsWrap=el("div","wallet-extras");ptsWrap.appendChild(ptsEl);if(boostChip)ptsWrap.appendChild(boostChip);wallet.appendChild(ptsWrap);
var stage=el("div","stage"),hero=el("button","hero");
hero.setAttribute("aria-label",SPEC.tap.label);hero.innerHTML=svg(SPEC.theme.hero);
var hint=el("div","taphint",SPEC.tap.label);
stage.appendChild(hero);stage.appendChild(hint);
var toasts=el("div","toasts");toasts.setAttribute("role","status");stage.appendChild(toasts);
var panel=el("section","panel"),tabs=el("div","tabs");tabs.setAttribute("role","tablist");
var TABS=[["gens",L.generators||"Build"],["ups",L.upgrades||"Upgrades"]];
var IAP=SPEC.monetization&&SPEC.monetization.iap&&SPEC.monetization.iap.length?SPEC.monetization.iap:null;
if(IAP)TABS.push(["store",L.store||"Store"]);
var tabBtns={},upBadge=el("span","badge");upBadge.hidden=true;
TABS.forEach(function(t){var b=el("button","tab",t[1]);b.setAttribute("role","tab");b.dataset.tab=t[0];tabBtns[t[0]]=b;tabs.appendChild(b);if(t[0]==="ups")b.appendChild(upBadge)});
var modes=el("div","modes"),modeBtns={};
[["1","×1"],["10","×10"],["max","Max"]].forEach(function(m){var b=el("button","chip",m[1]);b.dataset.mode=m[0];b.setAttribute("aria-label","Buy "+(m[0]==="max"?"as many as you can":m[0]));modeBtns[m[0]]=b;modes.appendChild(b)});
var list=el("div","list");
panel.appendChild(tabs);panel.appendChild(modes);panel.appendChild(list);
app.appendChild(top);app.appendChild(wallet);app.appendChild(stage);app.appendChild(panel);

/* ---------- toasts / modals ---------- */
var tq=[],tBusy=false;
function toast(msg){tq.push(msg);if(tq.length>3)tq.shift();if(!tBusy)nextToast()}
function nextToast(){var m=tq.shift();if(m==null){tBusy=false;return}tBusy=true;var t=el("div","toast",m);toasts.innerHTML="";toasts.appendChild(t);setTimeout(function(){if(t.parentNode)t.parentNode.removeChild(t);nextToast()},1900)}
var openModal=null;
function modal(o){
  closeModal();
  var scrim=el("div","scrim"),m=el("div","modal");m.setAttribute("role","dialog");m.setAttribute("aria-modal","true");
  if(o.art){var a=el("div","art");a.innerHTML=svg(o.art);m.appendChild(a)}
  var h=el("h2",null,o.title);m.appendChild(h);m.setAttribute("aria-label",o.title);
  if(o.text)m.appendChild(el("p",null,o.text));
  if(o.big!=null){var b=el("div","big");b.innerHTML=svg(CUR.icon);b.appendChild(el("span",null,o.big));m.appendChild(b)}
  if(o.body)m.appendChild(o.body);
  var acts=el("div","acts");
  (o.buttons||[]).forEach(function(bt){var x=el("button","btn"+(bt.ghost?" ghost":""),bt.label);x.addEventListener("click",function(){if(bt.keep!==true)closeModal();bt.onClick&&bt.onClick()});acts.appendChild(x)});
  m.appendChild(acts);scrim.appendChild(m);app.appendChild(scrim);openModal=scrim;
  var f=acts.querySelector("button");if(f)setTimeout(function(){try{f.focus({preventScroll:true})}catch(e){}},30);
  return scrim;
}
function closeModal(){if(openModal&&openModal.parentNode)openModal.parentNode.removeChild(openModal);openModal=null}

/* ---------- effects ---------- */
function floatAt(x,y,text){
  var r=app.getBoundingClientRect(),f=el("div","float",text);
  f.style.left=(x-r.left-14)+"px";f.style.top=(y-r.top-34)+"px";app.appendChild(f);
  setTimeout(function(){if(f.parentNode)f.parentNode.removeChild(f)},900);
}
function burst(x,y){
  if(reduce)return;
  var r=app.getBoundingClientRect();
  for(var i=0;i<4;i++){
    var p=el("div","part");p.innerHTML=svg(CUR.icon);
    var ang=Math.random()*Math.PI*2,d=40+Math.random()*40;
    p.style.left=(x-r.left-9)+"px";p.style.top=(y-r.top-9)+"px";
    p.style.setProperty("--dx",Math.cos(ang)*d+"px");p.style.setProperty("--dy",(Math.sin(ang)*d-20)+"px");p.style.setProperty("--rot",(Math.random()*240-120)+"deg");
    app.appendChild(p);(function(n){setTimeout(function(){if(n.parentNode)n.parentNode.removeChild(n)},750)})(p);
  }
}

/* ---------- tutorial coach ---------- */
var TUT=(SPEC.tutorial||[]).slice(0,4),coachEl=null,coachTarget=null;
var coachPref="auto";
function coach(text,target,pref){
  if(coachEl&&coachTarget===target&&coachEl.textContent===text)return;
  hideCoach();if(!text||!target)return;
  coachEl=el("div","coach",text);coachTarget=target;coachPref=pref||"auto";app.appendChild(coachEl);
  hint.classList.toggle("hidden",target===hero);placeCoach();
}
function placeCoach(){
  if(!coachEl||!coachTarget)return;
  var a=app.getBoundingClientRect(),t=coachTarget.getBoundingClientRect(),c=coachEl.getBoundingClientRect();
  if(!t.width){coachEl.style.visibility="hidden";return}coachEl.style.visibility="";
  var left=Math.max(10,Math.min(a.width-c.width-10,t.left-a.left+t.width/2-c.width/2));
  var roomAbove=t.top-a.top>c.height+20,above=coachPref==="below"?false:coachPref==="above"?roomAbove:roomAbove,topPx=above?t.top-a.top-c.height-12:t.bottom-a.top+12;
  coachEl.className="coach "+(above?"above":"below");
  coachEl.style.left=left+"px";coachEl.style.top=topPx+"px";
  coachEl.style.setProperty("--ax",Math.max(14,Math.min(c.width-14,t.left-a.left+t.width/2-left))+"px");
}
function hideCoach(){if(coachEl&&coachEl.parentNode)coachEl.parentNode.removeChild(coachEl);coachEl=null;coachTarget=null;hint.classList.remove("hidden")}
function tutorialStep(){
  if(openModal)return;
  if(S.tut===0&&TUT[0])coach(TUT[0],hero,"below");
  else if(S.tut===1&&TUT[1]){var first=list.querySelector('[data-gen="'+SPEC.generators[0].id+'"]');if(tab==="gens"&&first&&!first.disabled)coach(TUT[1],first);else hideCoach()}
  else if(S.tut===2&&TUT[2]){coach(TUT[2],rateEl,"below");S.tut=3;setTimeout(function(){if(S.tut===3){hideCoach();S.tut=TUT[3]?4:9;tutorialStep()}},4500)}
  else if(S.tut===4&&TUT[3]){coach(TUT[3],tabBtns.ups);setTimeout(function(){if(S.tut===4){hideCoach();S.tut=9}},4500)}
  else if(S.tut!==3&&S.tut!==4)hideCoach();
}

/* ---------- list rendering ---------- */
var tab="gens",rows=[];
function setTab(t){
  tab=t;Object.keys(tabBtns).forEach(function(k){tabBtns[k].setAttribute("aria-selected",k===t?"true":"false")});
  modes.hidden=t!=="gens";render();list.scrollTop=0;
}
function setMode(m){mode=m;Object.keys(modeBtns).forEach(function(k){modeBtns[k].classList.toggle("on",k===m);modeBtns[k].setAttribute("aria-pressed",k===m?"true":"false")});update()}
function priceHTML(n,c){return '<span class="price">'+(n?'<span class="n"></span>':"")+'<span class="c">'+svg(CUR.icon)+"<span></span></span></span>"}
var renderKey="";
function visibleGens(){
  var out=[];
  for(var i=0;i<SPEC.generators.length;i++){
    var g=SPEC.generators[i],prev=SPEC.generators[i-1];
    if(i===0||S.owned[g.id]>0||(prev&&S.owned[prev.id]>0))out.push({g:g,locked:false});
    else{out.push({g:g,locked:true});break}
  }
  return out;
}
function visibleUps(){
  return SPEC.upgrades.filter(function(u){
    if(S.bought[u.id])return false;
    if(u.requires&&(S.owned[u.requires.generator]||0)<u.requires.count)return false;
    if(u.target!=="tap"&&u.target!=="all"&&!(S.owned[u.target]>0))return false;
    return S.total>=u.cost*0.2||S.coins>=u.cost;
  }).sort(function(a,b){return a.cost-b.cost}).slice(0,6);
}
function render(){
  rows=[];list.innerHTML="";
  if(tab==="gens"){
    visibleGens().forEach(function(v){
      var g=v.g,b=el("button","row");
      if(v.locked){
        var prev=SPEC.generators[GI[g.id]-1];
        b.disabled=true;b.innerHTML='<span class="row-ic sil">'+svg(g.icon)+'</span><span class="row-main"><span class="row-name">???</span><span class="row-sub"></span></span>';
        b.querySelector(".row-sub").textContent="Buy a "+prev.name+" to discover";
        list.appendChild(b);return;
      }
      b.dataset.gen=g.id;
      b.innerHTML='<span class="row-ic">'+svg(g.icon)+'</span><span class="row-main"><span class="row-name"><span class="nm"></span><span class="own"></span></span><span class="row-sub"></span></span>'+priceHTML(true);
      b.querySelector(".nm").textContent=g.name;
      b.addEventListener("click",function(){buyGen(g.id,b)});
      list.appendChild(b);rows.push({type:"gen",g:g,el:b});
    });
    if(P){var card=el("div","prestige");card.innerHTML='<b></b><p></p><div class="bar"><i></i></div>';var pb=el("button","btn");card.appendChild(pb);pb.addEventListener("click",askPrestige);list.appendChild(card);rows.push({type:"prestige",el:card,btn:pb})}
  }else if(tab==="ups"){
    var ups=visibleUps();
    if(!ups.length)list.appendChild(el("div","empty","New upgrades appear as your "+(L.generators||"business").toLowerCase()+" grows."));
    ups.forEach(function(u){
      var b=el("button","row");b.dataset.up=u.id;
      b.innerHTML='<span class="row-ic">'+svg(u.icon||(u.target==="tap"?"bolt":"star"))+'</span><span class="row-main"><span class="row-name"></span><span class="row-sub"></span></span>'+priceHTML(false);
      b.querySelector(".row-name").textContent=u.name;b.querySelector(".row-sub").textContent=u.description;
      b.addEventListener("click",function(){buyUp(u.id,b)});
      list.appendChild(b);rows.push({type:"up",u:u,el:b});
    });
  }else if(tab==="store"){
    IAP.forEach(function(it){
      var b=el("button","row");b.dataset.iap=it.id;
      b.innerHTML='<span class="row-ic">'+svg(it.icon||"gem")+'</span><span class="row-main"><span class="row-name"></span><span class="row-sub"></span></span><span class="price"><span class="c"><span></span></span></span>';
      b.querySelector(".row-name").textContent=it.name;b.querySelector(".row-sub").textContent=it.description;b.querySelector(".price .c span").textContent=it.price;
      b.addEventListener("click",function(){buyIap(it)});
      list.appendChild(b);
    });
  }
  renderKey=keyNow();update();
}
function keyNow(){
  if(tab==="gens")return "g"+visibleGens().map(function(v){return v.g.id+(v.locked?"L":"")}).join(",");
  if(tab==="ups")return "u"+visibleUps().map(function(u){return u.id}).join(",");
  return tab;
}

/* ---------- actions ---------- */
function tap(x,y){
  var v=tapValue();earn(v);S.taps++;
  Sound.tap();Bridge.haptic();
  hero.classList.remove("pop");void hero.offsetWidth;hero.classList.add("pop");
  floatAt(x,y,"+"+fmt(v));burst(x,y);
  if(S.taps>=3)hint.classList.add("gone");
  if(S.tut===0&&S.taps>=5){S.tut=1;hideCoach()}
  update();
}
function buyGen(id,b){
  var g=G[id],n=buyCount(g),c=costOf(g,n);
  if(S.coins<c){Sound.no();if(b){b.classList.remove("shake");void b.offsetWidth;b.classList.add("shake")}return false}
  S.coins-=c;S.owned[id]+=n;Sound.buy();Bridge.haptic();
  Bridge.track("buy_generator",{id:id,count:n,owned:S.owned[id]});
  if(S.tut===1){S.tut=2;hideCoach()}
  save();update();return true;
}
function buyUp(id,b){
  var u=null;SPEC.upgrades.forEach(function(x){if(x.id===id)u=x});
  if(!u||S.bought[id])return false;
  if(S.coins<u.cost){Sound.no();if(b){b.classList.remove("shake");void b.offsetWidth;b.classList.add("shake")}return false}
  S.coins-=u.cost;S.bought[id]=true;Sound.win();Bridge.haptic();toast(u.name+"!");
  Bridge.track("buy_upgrade",{id:id});save();render();return true;
}
function buyIap(it){
  Bridge.track("iap_tap",{id:it.id});
  Bridge.purchase(it.id).then(function(ok){
    if(ok===false)return;
    if(it.grants&&it.grants.coins)earn(it.grants.coins);
    if(it.grants&&it.grants.boostMinutes)S.boostUntil=Math.max(S.boostUntil,Date.now())+it.grants.boostMinutes*60000;
    Sound.win();toast("Thanks! "+it.name+" added.");save();update();
  },function(){toast("Purchases work in the published app.")});
}
function watchBoost(){
  Bridge.rewardedAd().then(function(ok){if(ok===false)return;S.boostUntil=Math.max(S.boostUntil,Date.now())+5*60000;Sound.win();toast("2× income for 5 minutes");save();update()},function(){toast("Ads run in the published app.")});
}
function askPrestige(){
  var gain=prestigeGain();if(gain<1)return;
  modal({art:SPEC.theme.hero,title:P.name,text:"Start over with "+gain+" "+P.currencyName+". Each one adds "+Math.round(P.bonusPerPoint*100)+"% to everything you earn, forever.",
    buttons:[{label:P.name,onClick:doPrestige},{label:"Not yet",ghost:true}]});
}
function doPrestige(){
  var gain=prestigeGain();if(gain<1)return;
  S.points+=gain;S.resets++;S.coins=0;S.total=0;S.bought={};
  SPEC.generators.forEach(function(g){S.owned[g.id]=0});
  Sound.win();Bridge.track("prestige",{gain:gain,points:S.points});
  toast("+"+gain+" "+P.currencyName);save();setTab("gens");
}
function settings(){
  if(window.Feel){Feel.settingsPanel({onSound:function(v){S.sound=v;save()},onReset:function(){Store.del(KEY);S=fresh();S.sound=Kit.soundOn();S.tut=9;save();setTab("gens");toast("Fresh start")}});return}
  var body=el("div");
  var row=el("div","setting");row.appendChild(el("span",null,"Sound"));
  var sw=el("button","switch");sw.setAttribute("role","switch");sw.setAttribute("aria-checked",S.sound?"true":"false");sw.setAttribute("aria-label","Sound");
  sw.addEventListener("click",function(){S.sound=!S.sound;sw.setAttribute("aria-checked",S.sound?"true":"false");save()});
  row.appendChild(sw);body.appendChild(row);body.appendChild(el("div",null,"")).style.height="14px";
  modal({title:"Settings",body:body,buttons:[{label:"Done"},{label:"Reset progress",ghost:true,onClick:function(){
    modal({title:"Reset progress?",text:"This erases everything in "+SPEC.title+", including "+(P?P.currencyName:"upgrades")+". It can't be undone.",
      buttons:[{label:"Keep playing"},{label:"Erase and restart",ghost:true,onClick:function(){Store.del(KEY);S=fresh();S.tut=9;save();setTab("gens");toast("Fresh start")}}]});
  }}]});
}

/* ---------- milestones ---------- */
function checkMilestones(){
  var hit=-1;(SPEC.milestones||[]).forEach(function(m,i){if(!S.ms[i]&&S.lifetime>=m.coins){S.ms[i]=1;hit=i}});if(hit>=0){toast(SPEC.milestones[hit].message);Sound.win();Bridge.track("milestone",{i:hit})}
}

/* ---------- update (text only, cheap) ---------- */
function update(){
  coinsEl.textContent=fmt(S.coins);
  var r=rate();rateEl.textContent=fmtRate(r)+" "+CUR.name+" per second"+(boost()>1?" · 2× boost":"");
  if(P&&S.points>0){ptsEl.hidden=false;ptsEl.textContent=S.points+" "+P.currencyName+" · +"+Math.round(S.points*P.bonusPerPoint*100)+"%"}else ptsEl.hidden=true;
  if(boostChip){boostChip.hidden=r<=0;var on=boost()>1;boostChip.classList.toggle("on",on);boostChip.lastChild.textContent=on?Math.ceil((S.boostUntil-Date.now())/60000)+" min left":"2× boost"}
  if(keyNow()!==renderKey){render();return}
  rows.forEach(function(row){
    if(row.type==="gen"){
      var g=row.g,n=buyCount(g),c=costOf(g,n),b=row.el;
      b.querySelector(".own").textContent=S.owned[g.id]?"×"+S.owned[g.id]:"";
      var each=g.baseRate*upMult(g.id)*prestigeMult()*boost();
      b.querySelector(".row-sub").textContent=S.owned[g.id]?"Makes "+fmtRate(genRate(g))+"/s":"+"+fmtRate(each)+"/s each";
      b.querySelector(".n").textContent="Buy "+n;b.querySelector(".c span").textContent=fmt(c);
      b.disabled=S.coins<c;b.setAttribute("aria-label","Buy "+n+" "+g.name+" for "+fmt(c)+" "+CUR.name);
    }else if(row.type==="up"){
      row.el.querySelector(".c span").textContent=fmt(row.u.cost);row.el.disabled=S.coins<row.u.cost;
    }else if(row.type==="prestige"){
      var gain=prestigeGain(),pct=Math.min(1,S.total/P.threshold);
      row.el.querySelector("b").textContent=P.name;
      row.el.querySelector("p").textContent=gain>=1?"Earn "+gain+" "+P.currencyName+" (+"+Math.round(gain*P.bonusPerPoint*100)+"% forever)":"Reach "+fmt(P.threshold)+" "+CUR.name+" this run to unlock";
      row.el.querySelector(".bar i").style.width=(pct*100)+"%";
      row.btn.textContent=P.name;row.btn.hidden=gain<1;row.btn.disabled=gain<1;
    }
  });
  var anyUp=visibleUps().some(function(u){return S.coins>=u.cost});upBadge.hidden=!anyUp||tab==="ups";
  checkMilestones();
  tutorialStep();placeCoach();
}

/* ---------- input ---------- */
hero.addEventListener("pointerdown",function(e){if(e.button&&e.button!==0)return;e.preventDefault();tap(e.clientX,e.clientY)});
hero.addEventListener("click",function(e){if(e.detail===0){var r=hero.getBoundingClientRect();tap(r.left+r.width/2,r.top+r.height/2)}});
hero.addEventListener("contextmenu",function(e){e.preventDefault()});
Object.keys(tabBtns).forEach(function(k){tabBtns[k].addEventListener("click",function(){setTab(k)})});
Object.keys(modeBtns).forEach(function(k){modeBtns[k].addEventListener("click",function(){setMode(k)})});
gear.addEventListener("click",settings);
if(boostChip)boostChip.addEventListener("click",function(){if(boost()>1)return;modal({art:"bolt",title:"Double your income",text:"Watch a short ad to earn 2× for 5 minutes.",buttons:[{label:"Watch ad",onClick:watchBoost},{label:"Maybe later",ghost:true}]})});
window.addEventListener("resize",placeCoach);

/* ---------- loop ---------- */
var last=performance.now(),uiAcc=0,saveAcc=0;
function frame(now){
  var dt=Math.min(1,Math.max(0,(now-last)/1000));last=now;
  earn(rate()*dt);uiAcc+=dt;saveAcc+=dt;
  if(uiAcc>=0.1){uiAcc=0;update()}
  if(saveAcc>=5){saveAcc=0;save()}
  requestAnimationFrame(frame);
}
function welcomeBack(elapsedSec){
  var O=SPEC.offline,r=rate();
  if(!O||!O.enabled||r<=0||elapsedSec<60)return false;
  var secs=Math.min(elapsedSec,O.maxHours*3600),amt=r*secs*O.efficiency;
  if(!(amt>0))return false;
  var btns=[{label:"Collect",onClick:function(){earn(amt);Sound.buy();save();update()}}];
  if(RA)btns.push({label:"Watch ad for 2×",ghost:true,onClick:function(){Bridge.rewardedAd().then(function(){earn(amt*2);Sound.win();save();update()},function(){earn(amt);toast("Ads run in the published app.");save();update()})}});
  modal({art:SPEC.theme.hero,title:"Welcome back",text:"While you were away, your "+(L.generators||"business").toLowerCase()+" earned",big:fmt(amt),buttons:btns});
  Bridge.track("offline_collect",{seconds:Math.round(secs)});
  return true;
}
function daily(){
  var D=SPEC.daily;if(!D||!D.enabled)return false;
  var now=Date.now();
  if(!S.lastDaily){S.lastDaily=now;return false}
  if(now-S.lastDaily<20*3600*1000)return false;
  S.lastDaily=now;var amt=Math.max(D.reward,rate()*120);
  modal({art:"chest",title:"Daily reward",text:"Thanks for coming back. Here's your reward for today.",big:fmt(amt),buttons:[{label:"Claim",onClick:function(){earn(amt);Sound.win();save();update()}}]});
  return true;
}
document.addEventListener("visibilitychange",function(){
  if(document.hidden){save();return}
  var el2=(Date.now()-S.lastSeen)/1000;
  if(el2>=60)welcomeBack(el2);else if(el2>0)earn(rate()*el2);
  last=performance.now();save();update();
});
window.addEventListener("pagehide",save);

/* ---------- QA hooks ---------- */
if(QA){
  window.__sailor={
    spec:SPEC,get state(){return S},rate:rate,tapValue:tapValue,prestigeGain:prestigeGain,
    cost:function(id,n){return costOf(G[id],n||1)},
    give:function(x){earn(x);update()},
    warp:function(sec){earn(rate()*sec);update()},
    away:function(sec){S.lastSeen=Date.now()-sec*1000;Store.set(KEY,JSON.stringify(S));frozen=true},
    save:save,skipTutorial:function(){S.tut=9;hideCoach()},setTab:setTab,setMode:setMode
  };
}

/* ---------- boot ---------- */
setMode("1");setTab("gens");
var shown=false;
if(!isNew){var away=(Date.now()-S.lastSeen)/1000;shown=welcomeBack(away);if(!shown)shown=daily()}
else{S.lastDaily=Date.now();Bridge.track("first_open",{})}
if(!isNew&&S.tut<9&&S.taps>0&&S.tut===0)S.tut=1;
save();update();requestAnimationFrame(frame);
Bridge.track("open",{returning:!isNew});
})();
