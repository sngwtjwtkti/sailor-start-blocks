/* Sailor Feel kit v1.0: the layer that makes a game feel like a real game.
   Loads after kit.js. Patches Kit so every genre gets sound, music, haptics, juice and accessibility for free. */
(function(){
"use strict";
var K=window.Kit;if(!K)throw new Error("Feel needs the Kit");
if(window.Feel)return;
var SPEC=K.SPEC||{},QA=K.QA;
var F=window.Feel={version:"1.0",timeScale:1,autoRipple:true,noAuto:false};
var now=function(){return performance.now()};
function el(t,c,x){var e=document.createElement(t);if(c)e.className=c;if(x!=null)e.textContent=x;return e}
function clamp(v,a,b){return v<a?a:v>b?b:v}
function rnd(a,b){return a+Math.random()*(b-a)}

/* ---------- stats (the engine reads these to audit how much feel a game really has) ---------- */
var ST=F.stats={sfx:{},sfxTotal:0,musicStarts:0,ambient:0,voice:0,haptics:0,bursts:0,shakes:0,hitstops:0,flashes:0,vignettes:0,transitions:0,floats:0,combos:0,maxCombo:0,banners:0,rewards:0,achievements:0,tutorial:0,hints:0,settingsOpened:0,pauses:0,saves:0,xp:0,spatial:0,weather:0,zooms:0,captions:0,counts:0};
window.__feel=ST;

/* ---------- settings (persisted) ---------- */
var mq=window.matchMedia&&matchMedia("(prefers-reduced-motion: reduce)").matches;
if(QA&&document.body)document.body.classList.add("qa");
var setStore=K.store("sailor-feel-"+(SPEC.id||SPEC.title||"game"));
var S=F.settings=Object.assign({music:.7,sfx:1,ambient:.8,voice:1,haptics:true,shake:1,reduce:!!mq,text:1,contrast:false,cb:"none",captions:true,muted:false},setStore.get()||{});
if(SPEC.sound&&SPEC.sound.enabled===false)S.muted=true;
function saveSettings(){setStore.set(S)}

/* wrap the game's own saves so the audit can see that progress is saved */
var _store=K.store;
K.store=function(key){var s=_store(key);if(String(key).indexOf("sailor-feel-")===0)return s;var set=s.set;s.set=function(o){ST.saves++;return set(o)};return s};

/* ======================================================================
   AUDIO
   ====================================================================== */
var AC=null,master,comp,bus={},rev,nbuf,lastSfx={};
function ctx(){
  if(AC)return AC;
  var C=window.AudioContext||window.webkitAudioContext;if(!C)return null;
  try{AC=new C()}catch(e){return null}
  comp=AC.createDynamicsCompressor();comp.threshold.value=-16;comp.knee.value=18;comp.ratio.value=4;comp.attack.value=.004;comp.release.value=.2;
  master=AC.createGain();master.connect(comp);comp.connect(AC.destination);
  ["music","sfx","ambient","voice"].forEach(function(n){var g=AC.createGain();g.connect(master);bus[n]=g});
  var len=AC.sampleRate*1.8,ir=AC.createBuffer(2,len,AC.sampleRate);
  for(var c=0;c<2;c++){var d=ir.getChannelData(c);for(var i=0;i<len;i++)d[i]=(Math.random()*2-1)*Math.pow(1-i/len,2.6)}
  rev=AC.createConvolver();rev.buffer=ir;var rg=AC.createGain();rg.gain.value=.2;rev.connect(rg);rg.connect(master);
  nbuf=AC.createBuffer(1,AC.sampleRate*2,AC.sampleRate);var nd=nbuf.getChannelData(0);for(var j=0;j<nd.length;j++)nd[j]=Math.random()*2-1;
  applyVolumes(true);return AC;
}
function applyVolumes(instant){
  if(!AC)return;var t=AC.currentTime,m=S.muted?0:1,tc=instant?0:.06;
  master.gain.setTargetAtTime(.9*m,t,tc||.001);
  bus.music.gain.setTargetAtTime(S.music*.5,t,tc||.001);bus.sfx.gain.setTargetAtTime(S.sfx*.9,t,tc||.001);
  bus.ambient.gain.setTargetAtTime(S.ambient*.5,t,tc||.001);bus.voice.gain.setTargetAtTime(S.voice,t,tc||.001);
}
function resume(){var a=ctx();if(a&&a.state==="suspended")a.resume().catch(function(){});return a}
document.addEventListener("visibilitychange",function(){if(!AC)return;if(document.hidden)AC.suspend().catch(function(){});else resume()});

/* building blocks: everything connects to `out` */
function env(g,t,a,d,v){g.gain.cancelScheduledValues(t);g.gain.setValueAtTime(.0001,t);g.gain.linearRampToValueAtTime(v,t+a);g.gain.exponentialRampToValueAtTime(.0001,t+a+d)}
function osc(out,type,f0,f1,d,v,w,pm){
  var t=AC.currentTime+(w||0),o=AC.createOscillator(),g=AC.createGain();o.type=type;pm=pm||1;
  o.frequency.setValueAtTime(f0*pm,t);if(f1&&f1!==f0)o.frequency.exponentialRampToValueAtTime(Math.max(20,f1*pm),t+d);
  env(g,t,.006,d,v);o.connect(g);g.connect(out);o.start(t);o.stop(t+d+.05);
}
function noise(out,d,v,ftype,f0,f1,q,w){
  var t=AC.currentTime+(w||0),s=AC.createBufferSource(),f=AC.createBiquadFilter(),g=AC.createGain();s.buffer=nbuf;s.loop=true;
  f.type=ftype||"lowpass";f.Q.value=q||.8;f.frequency.setValueAtTime(f0||1000,t);if(f1)f.frequency.exponentialRampToValueAtTime(Math.max(30,f1),t+d);
  env(g,t,.004,d,v);s.connect(f);f.connect(g);g.connect(out);s.start(t,Math.random());s.stop(t+d+.05);
}
function bell(out,f,d,v,w,pm){[1,2.4,3.9].forEach(function(m,i){osc(out,"sine",f*m,f*m,d/(1+i*.6),v/(1+i*1.4),w,pm)})}
var N=function(n){return 440*Math.pow(2,(n-69)/12)};

var SFX={
  click:function(o,p){osc(o,"triangle",880,620,.06,.22,0,p)},
  back:function(o,p){osc(o,"triangle",640,420,.07,.2,0,p)},
  tap:function(o,p){osc(o,"sine",520,430,.08,.28,0,p);noise(o,.03,.08,"highpass",3000,3000)},
  pop:function(o,p){osc(o,"sine",300,700,.09,.3,0,p)},
  jump:function(o,p){osc(o,"square",260,620,.16,.13,0,p);osc(o,"sine",260,620,.16,.2,0,p)},
  land:function(o,p){noise(o,.12,.4,"lowpass",600,120);osc(o,"sine",130,55,.14,.45,0,p)},
  hit:function(o,p){noise(o,.09,.45,"bandpass",1800,400,1.4);osc(o,"square",230,90,.09,.22,0,p)},
  heavy:function(o,p){noise(o,.28,.6,"lowpass",900,70);osc(o,"sawtooth",120,38,.32,.35,0,p)},
  crit:function(o,p){SFX.hit(o,p);osc(o,"triangle",1200,2600,.22,.22,.02,p);bell(o,1760,.5,.12,.05,p)},
  explosion:function(o,p){noise(o,.95,.75,"lowpass",2400,50);osc(o,"sine",95,28,.75,.6,0,p);noise(o,.4,.3,"highpass",4000,800,.7,.02)},
  coin:function(o,p){osc(o,"square",988,988,.06,.15,0,p);osc(o,"square",1319,1319,.16,.15,.06,p)},
  pickup:function(o,p){[72,76,79].forEach(function(n,i){osc(o,"triangle",N(n),N(n),.11,.22,i*.055,p)})},
  powerup:function(o,p){osc(o,"sawtooth",180,1400,.5,.14,0,p);osc(o,"triangle",360,2800,.5,.14,0,p);bell(o,1568,.5,.12,.4,p)},
  success:function(o,p){[72,76,79,84].forEach(function(n,i){osc(o,"triangle",N(n),N(n),.3,.2,i*.09,p);osc(o,"sine",N(n)/2,N(n)/2,.3,.15,i*.09,p)})},
  fail:function(o,p){osc(o,"sawtooth",340,95,.65,.18,0,p);osc(o,"triangle",255,70,.7,.2,.1,p)},
  levelup:function(o,p){[67,72,76,79,84,88].forEach(function(n,i){osc(o,"square",N(n),N(n),.18,.1,i*.08,p);osc(o,"triangle",N(n),N(n),.3,.18,i*.08,p)});bell(o,2093,.9,.1,.5,p)},
  combo:function(o,p){osc(o,"triangle",660,660,.13,.22,0,p);osc(o,"sine",1320,1320,.1,.08,.02,p)},
  whoosh:function(o,p){noise(o,.32,.3,"bandpass",300,3200,1.1)},
  error:function(o,p){osc(o,"square",150,150,.1,.15,0,p);osc(o,"square",130,130,.14,.15,.12,p)},
  unlock:function(o,p){bell(o,1046,.8,.2,0,p);bell(o,1568,.8,.16,.12,p)},
  splash:function(o,p){noise(o,.4,.4,"highpass",1500,5000,.6);noise(o,.3,.3,"bandpass",600,200,.9,.04)},
  step:function(o,p){noise(o,.05,.18,"lowpass",500,220)},
  shoot:function(o,p){osc(o,"sawtooth",950,110,.13,.2,0,p);noise(o,.06,.2,"highpass",2500,2500)},
  magic:function(o,p){[0,1,2,3,4].forEach(function(i){osc(o,"sine",1200+i*310,2000+i*410,.4,.08,i*.04,p)})},
  heal:function(o,p){[76,79,83].forEach(function(n,i){osc(o,"sine",N(n),N(n),.3,.16,i*.07,p)})},
  swipe:function(o,p){noise(o,.14,.2,"bandpass",1200,2800,1.4)},
  swoosh:function(o,p){noise(o,.22,.25,"bandpass",500,2200,1.2)},
  tick:function(o,p){osc(o,"square",1500,1500,.02,.1,0,p)},
  alarm:function(o,p){osc(o,"square",880,880,.14,.15,0,p);osc(o,"square",660,660,.14,.15,.18,p)}
};
F.sfxNames=Object.keys(SFX);

/* F.sfx(name,{vol,pitch,pan,at:[x,y,z]}) */
F.sfx=function(name,o){
  o=o||{};var fn=SFX[name];if(!fn)return;
  ST.sfx[name]=(ST.sfx[name]||0)+1;ST.sfxTotal++;
  var t=now();if(lastSfx[name]&&t-lastSfx[name]<28)return;lastSfx[name]=t;
  if(S.muted||S.sfx<=0)return;
  var a=resume();if(!a||a.state!=="running"&&a.state!=="suspended")return;
  var g=a.createGain();g.gain.value=o.vol==null?1:o.vol;var dest=g;
  if(o.at){ST.spatial++;var p=a.createPanner();p.panningModel="HRTF";p.distanceModel="inverse";p.refDistance=o.ref||4;p.rolloffFactor=o.rolloff==null?1.2:o.rolloff;
    if(p.positionX){p.positionX.value=o.at[0];p.positionY.value=o.at[1];p.positionZ.value=o.at[2]}else p.setPosition(o.at[0],o.at[1],o.at[2]);
    g.connect(p);p.connect(bus.sfx);if(o.wet!==0){var w=a.createGain();w.gain.value=.5;p.connect(w);w.connect(rev)}}
  else if(o.pan&&a.createStereoPanner){var sp=a.createStereoPanner();sp.pan.value=clamp(o.pan,-1,1);g.connect(sp);sp.connect(bus.sfx)}
  else{g.connect(bus.sfx);var w2=a.createGain();w2.gain.value=.18;g.connect(w2);w2.connect(rev)}
  try{fn(dest,o.pitch||1)}catch(e){}
};
/* listener for spatial audio: position and forward vector (use the camera) */
F.listener=function(pos,fwd,up){
  var a=ctx();if(!a)return;var L=a.listener;up=up||[0,1,0];
  if(L.positionX){L.positionX.value=pos[0];L.positionY.value=pos[1];L.positionZ.value=pos[2];L.forwardX.value=fwd[0];L.forwardY.value=fwd[1];L.forwardZ.value=fwd[2];L.upX.value=up[0];L.upY.value=up[1];L.upZ.value=up[2]}
  else{L.setPosition(pos[0],pos[1],pos[2]);L.setOrientation(fwd[0],fwd[1],fwd[2],up[0],up[1],up[2])}
};

/* ---------- procedural music: seeded, layered, reacts to intensity ---------- */
var SC={maj:[0,2,4,5,7,9,11],min:[0,2,3,5,7,8,10],dor:[0,2,3,5,7,9,10],mix:[0,2,4,5,7,9,10],pent:[0,2,4,7,9],mpent:[0,3,5,7,10],phr:[0,1,3,5,7,8,10]};
var MOODS={
  epic:{bpm:98,root:50,scale:"min",prog:[0,5,3,4],bass:"sawtooth",pad:"sawtooth",lead:"square",drums:2,swing:0},
  adventure:{bpm:108,root:55,scale:"mix",prog:[0,3,4,0,5,3,4,4],bass:"triangle",pad:"sawtooth",lead:"triangle",drums:2,swing:0},
  happy:{bpm:122,root:60,scale:"maj",prog:[0,4,5,3],bass:"triangle",pad:"triangle",lead:"square",drums:2,swing:.08},
  cozy:{bpm:84,root:57,scale:"pent",prog:[0,5,3,4],bass:"sine",pad:"triangle",lead:"sine",drums:1,swing:.12},
  chill:{bpm:76,root:53,scale:"dor",prog:[0,3,6,4],bass:"sine",pad:"triangle",lead:"sine",drums:1,swing:.18},
  tense:{bpm:112,root:48,scale:"phr",prog:[0,1,0,6],bass:"sawtooth",pad:"sawtooth",lead:"sawtooth",drums:2,swing:0},
  mysterious:{bpm:70,root:52,scale:"dor",prog:[0,6,3,5],bass:"sine",pad:"sawtooth",lead:"sine",drums:0,swing:0},
  dark:{bpm:66,root:45,scale:"min",prog:[0,0,5,6],bass:"sawtooth",pad:"sawtooth",lead:"sine",drums:1,swing:0},
  retro:{bpm:132,root:57,scale:"min",prog:[0,5,3,4],bass:"square",pad:"square",lead:"square",drums:2,swing:0},
  sea:{bpm:92,root:55,scale:"dor",prog:[0,3,4,0],bass:"sine",pad:"triangle",lead:"triangle",drums:1,swing:.1}
};
F.moods=Object.keys(MOODS);
var M={on:false,mood:null,timer:null,next:0,step:0,I:.55,tgtI:.55,rng:null,cfg:null,sh:0,stop:null};
function sdeg(sc,d){var n=sc.length,o=Math.floor(d/n);return sc[((d%n)+n)%n]+12*o}
function mtick(){
  var a=AC;if(!a||!M.on)return;
  M.I+=(M.tgtI-M.I)*.15;
  var c=M.cfg,sd=60/c.bpm/2;
  while(M.next<a.currentTime+.3){mstep(M.step,M.next,sd);M.next+=sd*(M.step%2===0?1+c.swing:1-c.swing);M.step++}
}
function lay(min){return clamp((M.I-min)*3.2,0,1)}
function mstep(s,t,sd){
  var c=M.cfg,sc=SC[c.scale],bar=Math.floor(s/8),pos=s%8,deg=c.prog[bar%c.prog.length],root=c.root+sdeg(sc,deg);
  var out=bus.music,r=M.rng,w=t-AC.currentTime;
  function note(type,f,d,v,filt){var o=AC.createOscillator(),g=AC.createGain(),tt=t;o.type=type;o.frequency.value=f;
    var node=g;if(filt){var fl=AC.createBiquadFilter();fl.type="lowpass";fl.frequency.value=filt;o.connect(fl);fl.connect(g)}else o.connect(g);
    g.gain.setValueAtTime(.0001,tt);g.gain.linearRampToValueAtTime(v,tt+.008);g.gain.exponentialRampToValueAtTime(.0001,tt+d);g.connect(out);o.start(tt);o.stop(tt+d+.05)}
  /* pad: one chord per bar */
  if(pos===0){var lv=lay(0);if(lv>0)[0,2,4].forEach(function(k,i){var f=N(root+sdeg(sc,k)+12*(i>1?0:0)),dur=sd*8;
    [-6,6].forEach(function(dt){var o=AC.createOscillator(),g=AC.createGain(),fl=AC.createBiquadFilter();o.type=c.pad;o.frequency.value=f;o.detune.value=dt;fl.type="lowpass";fl.frequency.value=900+M.I*1400;
      g.gain.setValueAtTime(.0001,t);g.gain.linearRampToValueAtTime(.05*lv,t+dur*.35);g.gain.linearRampToValueAtTime(.0001,t+dur);o.connect(fl);fl.connect(g);g.connect(out);o.start(t);o.stop(t+dur+.1)})})}
  /* bass */
  var bl=lay(.12);if(bl>0&&(pos===0||pos===3||pos===4||pos===6&&M.I>.7))note(c.bass,N(root-24),sd*(pos===0?2.2:1.2),.2*bl,c.bass==="sawtooth"?420:900);
  /* lead: seeded melody that walks the scale */
  var ll=lay(.3);if(ll>0&&(pos===0||pos===2||pos===3||pos===5||pos===7&&r()>.5)&&r()>.18){
    M.sh=clamp(M.sh+Math.floor(r()*5)-2,-3,6);var tone=sdeg(sc,deg+[0,2,4][Math.floor(r()*3)]+M.sh);
    note(c.lead,N(root+12+tone),sd*(1.3+r()),.085*ll,2600);if(r()>.7)note(c.lead,N(root+24+tone),sd*.8,.03*ll,3200)}
  /* drums */
  if(c.drums){var dl=lay(.42);if(dl>0){
    if(pos===0||pos===4){osc(out,"sine",150,45,.16,.5*dl,w)}
    if(c.drums>1&&(pos===2||pos===6)&&M.I>.55)noise(out,.07,.14*dl,"bandpass",1800,1800,1,w);
    if(c.drums>1&&pos%2===1)noise(out,.03,.07*dl,"highpass",7000,7000,.5,w);
    if(pos===4&&M.I>.7)noise(out,.14,.22*dl,"bandpass",2200,1400,.8,w)}}
  /* every 4 bars: a rising fill to keep it alive */
  if(bar%4===3&&pos===7&&M.I>.5)noise(out,sd,.12,"bandpass",600,5000,1.2,w);
}
F.music={
  get on(){return M.on},
  play:function(mood,o){
    o=o||{};var cfg=MOODS[mood]||MOODS.adventure;F.music.stop(true);
    var a=resume();if(!a)return;cfg=Object.assign({},cfg);if(o.bpm)cfg.bpm=o.bpm;
    M.cfg=cfg;M.mood=mood;M.rng=K.rng(o.seed||(SPEC.seed|0)||hash(SPEC.title||mood));M.I=M.tgtI=o.intensity==null?.55:o.intensity;M.sh=0;M.step=0;M.next=a.currentTime+.12;M.on=true;ST.musicStarts++;
    M.timer=setInterval(mtick,45);mtick();
  },
  stop:function(quick){if(M.timer){clearInterval(M.timer);M.timer=null}M.on=false},
  intensity:function(x){M.tgtI=clamp(x,0,1)},
  stinger:function(kind){var a=resume();if(!a||S.muted)return;F.sfx(kind==="lose"?"fail":kind==="level"?"levelup":"success",{vol:.9})},
  duck:function(ms){if(!AC)return;var t=AC.currentTime;bus.music.gain.cancelScheduledValues(t);bus.music.gain.setTargetAtTime(S.music*.18,t,.05);bus.music.gain.setTargetAtTime(S.music*.5,t+(ms||600)/1000,.25)}
};
function hash(s){var h=2166136261;for(var i=0;i<s.length;i++){h^=s.charCodeAt(i);h=Math.imul(h,16777619)}return h>>>0}

/* ---------- ambient beds ---------- */
var AMB={};
F.ambient={
  play:function(kind,vol){
    var a=resume();if(!a)return;if(AMB[kind])return;ST.ambient++;vol=vol==null?1:vol;
    var s=a.createBufferSource(),f=a.createBiquadFilter(),g=a.createGain(),lfo=a.createOscillator(),lg=a.createGain();s.buffer=nbuf;s.loop=true;
    var cfg={wind:["bandpass",420,1.2,.35,.12],rain:["highpass",3200,.4,.28,.0],ocean:["lowpass",500,.7,.5,.09],fire:["bandpass",900,.5,.22,3.2],night:["highpass",5200,6,.05,.4],cave:["lowpass",180,1,.4,.05]}[kind];
    if(!cfg)return;f.type=cfg[0];f.frequency.value=cfg[1];f.Q.value=cfg[2];g.gain.value=cfg[3]*vol;lfo.frequency.value=cfg[4]||.1;lg.gain.value=kind==="ocean"?cfg[3]*.7*vol:kind==="fire"?cfg[3]*.9*vol:cfg[3]*.35*vol;
    lfo.connect(lg);lg.connect(g.gain);s.connect(f);f.connect(g);g.connect(bus.ambient);s.start(0,Math.random());lfo.start();AMB[kind]={s:s,g:g,lfo:lfo};
  },
  stop:function(kind){var k=AMB[kind];if(!k)return;try{k.g.gain.setTargetAtTime(0,AC.currentTime,.3);k.s.stop(AC.currentTime+1.2);k.lfo.stop(AC.currentTime+1.2)}catch(e){}delete AMB[kind]},
  stopAll:function(){Object.keys(AMB).forEach(F.ambient.stop)}
};

/* ---------- voice (device speech) + captions ---------- */
var voiceChoice=null;
F.voice={
  say:function(text,o){
    o=o||{};ST.voice++;F.caption(text,o.who);
    if(S.muted||S.voice<=0||!window.speechSynthesis||QA)return;
    try{var u=new SpeechSynthesisUtterance(text);u.rate=o.rate||1;u.pitch=o.pitch||1;u.volume=clamp(S.voice,0,1);
      var vs=speechSynthesis.getVoices();if(!voiceChoice&&vs.length)voiceChoice=vs.filter(function(v){return /^en/i.test(v.lang)})[0]||vs[0];if(voiceChoice)u.voice=voiceChoice;
      speechSynthesis.speak(u)}catch(e){}
  },
  stop:function(){try{window.speechSynthesis&&speechSynthesis.cancel()}catch(e){}}
};

/* ======================================================================
   HAPTICS
   ====================================================================== */
var HP={tap:[6],light:[8],selection:[4],medium:[16],heavy:[30,20,40],impact:[22],success:[10,40,16,40,26],error:[40,40,40,40,60],warning:[24,40,24],rumble:[14,10,14,10,14,10,14],combo:[6,20,10]};
F.haptic=function(kind){
  ST.haptics++;if(!S.haptics)return;kind=kind||"light";if(navigator.userActivation&&!navigator.userActivation.hasBeenActive)return;/* browsers block vibration before the first tap */
  try{var N2=window.SailorNative;if(N2&&N2.haptic)N2.haptic(kind);else if(navigator.vibrate)navigator.vibrate(HP[kind]||HP.light)}catch(e){}
};

/* ======================================================================
   LAYERS: particles canvas, flash, vignette, floating text, combo
   ====================================================================== */
var L={},fxc,fxx,P=[],raf=0,lastT=0,W=0,H=0,DPR=1,stage=null,shk={a:0,ms:0,t0:0,dur:0},zoom={s:1,t0:0,dur:0,amt:0},chroma=0,emit={},weather=null,wAcc=0;
function size(){if(!K.root||!fxc)return;var r=K.root.getBoundingClientRect();W=r.width;H=r.height;DPR=Math.min(2,window.devicePixelRatio||1);fxc.width=Math.round(W*DPR);fxc.height=Math.round(H*DPR);fxx=fxc.getContext("2d");if(fxx)fxx.setTransform(DPR,0,0,DPR,0,0)}
function mountLayers(){
  var app=K.root;if(!app)return;
  if(L.layer&&L.layer.parentNode===app){stage=app.querySelector(".stage")||app.querySelector("#stage")||stage;size();return}
  if(L.layer)L.layer.remove();
  var layer=el("div","feel-layer");layer.setAttribute("aria-hidden","true");
  fxc=el("canvas","feel-fx");layer.appendChild(fxc);
  L.layer=layer;L.flash=el("div","feel-flash");L.vig=el("div","feel-vig");L.edge=el("div","feel-edge");L.floats=el("div","feel-layer");L.combo=el("div","feel-combo");
  L.combo.innerHTML='<b>x2</b><i>COMBO</i><div class="bar"><u></u></div>';
  [L.vig,L.flash,L.edge,L.floats,L.combo].forEach(function(n){layer.appendChild(n)});
  L.floats.style.zIndex=0;app.appendChild(layer);
  stage=app.querySelector(".stage")||app.querySelector("#stage")||null;size();applyA11y();
}
window.addEventListener("resize",function(){size()});
F.stageEl=function(e){stage=e};
/* games whose own runtime builds the page (e.g. idle) call this once the page exists */
F.attach=function(app){if(!app)return;K.root=app;mountLayers()};
F.xy=function(e){var r=e.getBoundingClientRect(),b=K.root.getBoundingClientRect();return [r.left-b.left+r.width/2,r.top-b.top+r.height/2]};
F.fromWorld=function(world,p){var q=world.project(p);return [q[0],q[1]]};

/* ---------- particles ---------- */
var PAL=function(){var t=SPEC.theme&&SPEC.theme.palette||{};return [t.accent||"#ff7a59",t.art1||"#ffd23f",t.art2||"#5ad1ff",t.art3||"#ff5ab1","#ffffff"]};
var PRE={
  burst:function(x,y,o){for(var i=0;i<(o.n||18);i++){var a=rnd(0,6.28),v=rnd(90,320)*(o.power||1);add({x:x,y:y,vx:Math.cos(a)*v,vy:Math.sin(a)*v-40,g:520,d:.9,life:rnd(.4,.85),s:rnd(3,7),e:0,c:pick(o.colors||PAL()),sh:"c",add:true})}},
  spark:function(x,y,o){for(var i=0;i<(o.n||12);i++){var a=rnd(0,6.28),v=rnd(150,420);add({x:x,y:y,vx:Math.cos(a)*v,vy:Math.sin(a)*v,g:300,d:.88,life:rnd(.25,.55),s:rnd(2,4),e:0,c:pick(o.colors||["#fff6b0","#ffd23f","#ffffff"]),sh:"l",add:true})}},
  confetti:function(x,y,o){for(var i=0;i<(o.n||70);i++){var a=rnd(-2.6,-.5),v=rnd(220,640);add({x:x,y:y,vx:Math.cos(a)*v*(o.spread||1),vy:Math.sin(a)*v,g:620,d:.985,life:rnd(1.4,2.4),s:rnd(5,10),e:rnd(4,8),c:pick(o.colors||PAL().concat(["#5ad1ff","#ff5ab1","#b9ff5a"])),sh:"r",rot:rnd(0,6.28),spin:rnd(-12,12),flutter:true})}},
  coins:function(x,y,o){for(var i=0;i<(o.n||12);i++){var a=rnd(-2.5,-.6),v=rnd(200,480);add({x:x,y:y,vx:Math.cos(a)*v,vy:Math.sin(a)*v,g:900,d:.99,life:rnd(.8,1.2),s:rnd(6,9),e:rnd(5,8),c:"#ffd23f",sh:"c",add:true,rim:"#b8790a"})}},
  smoke:function(x,y,o){for(var i=0;i<(o.n||8);i++)add({x:x+rnd(-8,8),y:y,vx:rnd(-30,30),vy:rnd(-60,-20),g:-20,d:.96,life:rnd(.6,1.1),s:rnd(10,18),e:rnd(30,46),c:o.color||"#9aa0a6",sh:"c",alpha:.45,fade:true})},
  dust:function(x,y,o){for(var i=0;i<(o.n||10);i++){var d=i%2?1:-1;add({x:x,y:y,vx:d*rnd(30,140),vy:rnd(-60,-10),g:60,d:.9,life:rnd(.3,.55),s:rnd(4,8),e:rnd(10,16),c:o.color||"#d8c8a8",sh:"c",alpha:.55,fade:true})}},
  embers:function(x,y,o){for(var i=0;i<(o.n||14);i++)add({x:x+rnd(-14,14),y:y,vx:rnd(-30,30),vy:rnd(-140,-40),g:-30,d:.97,life:rnd(.8,1.5),s:rnd(2,4),e:0,c:pick(["#ffb347","#ff7a3d","#ffd23f"]),sh:"c",add:true})},
  explosion:function(x,y,o){PRE.ring(x,y,{color:"#ffd28a",r:90});PRE.spark(x,y,{n:22,colors:["#fff3b0","#ff9a3d","#ff5a2a"]});for(var i=0;i<(o.n||26);i++){var a=rnd(0,6.28),v=rnd(40,260);add({x:x,y:y,vx:Math.cos(a)*v,vy:Math.sin(a)*v,g:80,d:.9,life:rnd(.4,.8),s:rnd(8,14),e:rnd(2,6),c:pick(["#ff7a2a","#ffb347","#ffe28a"]),sh:"c",add:true})}PRE.smoke(x,y,{n:10,color:"#555"})},
  ring:function(x,y,o){add({x:x,y:y,vx:0,vy:0,g:0,d:1,life:o.life||.5,s:4,e:o.r||70,c:o.color||"#fff",sh:"o",lw:o.lw||4,alpha:.9})},
  heal:function(x,y,o){for(var i=0;i<(o.n||8);i++)add({x:x+rnd(-18,18),y:y+rnd(-6,10),vx:rnd(-20,20),vy:rnd(-110,-50),g:-30,d:.97,life:rnd(.7,1.1),s:rnd(7,11),e:rnd(5,8),c:o.color||"#5af0a0",sh:"+",add:true})},
  hit:function(x,y,o){PRE.ring(x,y,{color:o.color||"#fff",r:46,life:.28,lw:3});for(var i=0;i<(o.n||9);i++){var a=rnd(0,6.28),v=rnd(140,300);add({x:x,y:y,vx:Math.cos(a)*v,vy:Math.sin(a)*v,g:0,d:.84,life:rnd(.18,.34),s:rnd(2,3.5),e:0,c:o.color||"#fff",sh:"l",add:true})}},
  magic:function(x,y,o){for(var i=0;i<(o.n||20);i++){var a=rnd(0,6.28),v=rnd(30,140);add({x:x,y:y,vx:Math.cos(a)*v,vy:Math.sin(a)*v-30,g:-50,d:.94,life:rnd(.6,1.2),s:rnd(3,7),e:0,c:pick(o.colors||["#b88cff","#7ad7ff","#ffffff","#ff8ad8"]),sh:"s",rot:rnd(0,6.28),spin:rnd(-6,6),add:true})}},
  stars:function(x,y,o){for(var i=0;i<(o.n||10);i++){var a=rnd(0,6.28),v=rnd(80,260);add({x:x,y:y,vx:Math.cos(a)*v,vy:Math.sin(a)*v-80,g:380,d:.92,life:rnd(.6,1),s:rnd(7,12),e:2,c:o.color||"#ffd23f",sh:"s",rot:rnd(0,6.28),spin:rnd(-8,8),add:true})}}
};
function pick(a){return a[Math.floor(Math.random()*a.length)]}
function limit(){return Math.round((QA?260:900)*(S.reduce?.35:1))}
function add(p){if(P.length>=limit())return;p.age=0;p.rot=p.rot||0;p.spin=p.spin||0;p.alpha=p.alpha==null?1:p.alpha;P.push(p);kick()}
F.fx={
  burst:function(x,y,preset,o){o=o||{};if(typeof preset==="object"){o=preset;preset="burst"}ST.bursts++;var f=PRE[preset||"burst"];if(!f)return;if(!fxc)return;if(S.reduce&&o.n==null)o.n=Math.max(3,Math.round(({confetti:70,burst:18,spark:12}[preset||"burst"]||14)*.3));f(x,y,o)},
  at:function(el,preset,o){var p=F.xy(el);F.fx.burst(p[0],p[1],preset,o)},
  weather:function(kind,intensity){weather=kind&&kind!=="none"?{k:kind,i:intensity==null?.6:intensity}:null;ST.weather++;if(weather)kick()},
  clear:function(){P.length=0},
  count:function(){return P.length}
};
function kick(){if(!raf){lastT=now();raf=requestAnimationFrame(fxLoop)}}
function fxLoop(t){
  raf=-1;var dt=Math.min(.05,(t-lastT)/1000);lastT=t;if(!(dt>0))dt=.016;
  /* weather emitter */
  if(weather&&fxc){var rate=(weather.k==="rain"?140:weather.k==="snow"?40:weather.k==="leaves"?10:24)*weather.i*(S.reduce?.3:1);wAcc+=rate*dt;
    while(wAcc>=1){wAcc--;var x=rnd(-40,W+40);
      if(weather.k==="rain")add({x:x,y:-10,vx:-80,vy:rnd(700,980),g:0,d:1,life:rnd(.5,.9),s:1.4,e:1.4,c:"#cfe6ff",sh:"v",alpha:.55});
      else if(weather.k==="snow")add({x:x,y:-10,vx:rnd(-20,20),vy:rnd(40,90),g:0,d:1,life:rnd(4,7),s:rnd(2,4.5),e:rnd(2,4.5),c:"#ffffff",sh:"c",alpha:.85,sway:rnd(0,6)});
      else if(weather.k==="leaves")add({x:x,y:-10,vx:rnd(-40,40),vy:rnd(50,100),g:0,d:1,life:rnd(4,6),s:rnd(5,8),e:rnd(5,8),c:pick(["#e07b39","#c9a227","#8a9a3c"]),sh:"r",rot:rnd(0,6),spin:rnd(-4,4),sway:rnd(0,6)});
      else add({x:x,y:H+10,vx:rnd(-20,20),vy:rnd(-110,-50),g:0,d:1,life:rnd(2,4),s:rnd(1.5,3),e:0,c:pick(["#ffb347","#ff7a3d"]),sh:"c",add:true})}}
  if(fxx){fxx.clearRect(0,0,W,H);
    for(var i=P.length-1;i>=0;i--){var p=P[i];p.age+=dt;if(p.age>=p.life){P.splice(i,1);continue}
      var k=p.age/p.life;p.vy+=p.g*dt;var dd=Math.pow(p.d,dt*60);p.vx*=dd;p.vy*=dd;if(p.sway!=null)p.x+=Math.sin(p.age*2+p.sway)*20*dt;
      if(p.flutter)p.vx+=Math.sin(p.age*9+i)*30*dt;p.x+=p.vx*dt;p.y+=p.vy*dt;p.rot+=p.spin*dt;
      var s=p.s+(p.e-p.s)*k,a=p.alpha*(p.fade?(1-k):(k>.7?(1-k)/.3:1));if(a<=0)continue;
      fxx.globalAlpha=a;fxx.globalCompositeOperation=p.add?"lighter":"source-over";fxx.fillStyle=p.c;fxx.strokeStyle=p.c;
      switch(p.sh){
        case"c":fxx.beginPath();fxx.arc(p.x,p.y,Math.max(.1,s),0,6.283);fxx.fill();if(p.rim){fxx.strokeStyle=p.rim;fxx.lineWidth=1.2;fxx.stroke()}break;
        case"r":fxx.save();fxx.translate(p.x,p.y);fxx.rotate(p.rot);var sq=Math.abs(Math.cos(p.age*8+i));fxx.fillRect(-s/2,-s*.3*sq-.5,s,s*.6*sq+1);fxx.restore();break;
        case"l":fxx.lineWidth=Math.max(1,s*.6);fxx.lineCap="round";fxx.beginPath();fxx.moveTo(p.x,p.y);fxx.lineTo(p.x-p.vx*.04,p.y-p.vy*.04);fxx.stroke();break;
        case"v":fxx.lineWidth=p.s;fxx.beginPath();fxx.moveTo(p.x,p.y);fxx.lineTo(p.x+p.vx*.025,p.y+p.vy*.025);fxx.stroke();break;
        case"o":fxx.lineWidth=p.lw*(1-k);fxx.beginPath();fxx.arc(p.x,p.y,Math.max(.1,s),0,6.283);fxx.stroke();break;
        case"s":fxx.save();fxx.translate(p.x,p.y);fxx.rotate(p.rot);fxx.beginPath();for(var q=0;q<8;q++){var rr=q%2?s*.42:s;fxx.lineTo(Math.cos(q*.785)*rr,Math.sin(q*.785)*rr)}fxx.closePath();fxx.fill();fxx.restore();break;
        case"+":fxx.fillRect(p.x-s/2,p.y-s*.17,s,s*.34);fxx.fillRect(p.x-s*.17,p.y-s/2,s*.34,s);break}}
    fxx.globalAlpha=1;fxx.globalCompositeOperation="source-over"}
  stageFx(t);
  raf=(P.length||weather||shk.a>0||zoom.s!==1||chroma>0)?requestAnimationFrame(fxLoop):0;
}

/* ---------- screen shake, zoom punch, chroma, hit-stop ---------- */
function stageFx(t){
  var el2=stage;if(!el2)return;var tx=0,ty=0,sc=1;
  if(el2.__feelBaseTransform==null)el2.__feelBaseTransform=el2.style.transform;
  if(el2.__feelBaseFilter==null)el2.__feelBaseFilter=el2.style.filter;
  if(shk.a>0){var k=(t-shk.t0)/shk.dur;if(k>=1){shk.a=0}else{var a=shk.amp*(1-k)*(1-k);tx=(Math.random()*2-1)*a;ty=(Math.random()*2-1)*a}}
  if(zoom.s!==1||zoom.amt){var z=(t-zoom.t0)/zoom.dur;if(z>=1){zoom.amt=0;zoom.s=1}else{zoom.s=1+zoom.amt*Math.sin(Math.PI*z)}sc=zoom.s}
  var tr=(tx||ty||sc!==1)?"translate("+tx.toFixed(1)+"px,"+ty.toFixed(1)+"px) scale("+sc.toFixed(4)+")":"";
  if(el2.__ft!==tr){el2.style.transform=(el2.__feelBaseTransform+" "+tr).trim();el2.__ft=tr}
  if(chroma>0){chroma-=16;el2.style.filter=(el2.__feelBaseFilter+" "+(chroma>0?"drop-shadow(3px 0 0 rgba(255,0,60,.55)) drop-shadow(-3px 0 0 rgba(0,200,255,.55))":"")).trim()}
}
F.shake=function(amp,ms){ST.shakes++;if(QA)return;var m=S.shake*(S.reduce?0:1);if(m<=0)return;amp=(amp==null?8:amp)*m;ms=ms||280;if(shk.a>0&&shk.amp>amp)return;shk={a:1,amp:amp,t0:now(),dur:ms};kick()};
F.zoom=function(amt,ms){ST.zooms++;if(S.reduce||QA)return;zoom={s:1,t0:now(),dur:ms||260,amt:amt==null?.04:amt};kick()};
F.chroma=function(ms){if(S.reduce||QA)return;chroma=ms||140;kick()};
var hs=0;
F.hitStop=function(ms){ST.hitstops++;ms=(ms||70)*(S.reduce?.4:1);F.timeScale=.02;clearTimeout(hs);hs=setTimeout(function(){F.timeScale=1},ms)};
F.slowmo=function(scale,ms){F.timeScale=scale==null?.35:scale;clearTimeout(hs);hs=setTimeout(function(){F.timeScale=1},ms||600)};
F.dt=function(d){return d*F.timeScale};
F.flash=function(color,ms,alpha){if(!L.flash)return;ST.flashes++;if(S.reduce)alpha=Math.min(alpha==null?.55:alpha,.2);var f=L.flash;f.classList.remove("go");void f.offsetWidth;f.style.setProperty("--fc",color||"#fff");f.style.setProperty("--ms",(ms||180)+"ms");f.style.setProperty("--fa",alpha==null?.55:alpha);f.classList.add("go")};
F.vignette=function(color,strength,ms){if(!L.vig)return;ST.vignettes++;L.vig.style.setProperty("--vc",color||"rgba(255,40,40,.75)");L.vig.style.opacity=strength==null?.9:strength;if(ms!==0){setTimeout(function(){L.vig.style.opacity=0},ms||420)}};
/* damage: red edge pulse + shake + haptic + sound. dir is optional degrees (0=right) for a directional indicator */
F.damage=function(amount,dir){
  F.vignette("rgba(255,30,30,.8)",.9,380);F.shake(Math.min(14,6+(amount||1)*2),260);F.haptic("heavy");F.sfx("hit");
  if(dir!=null&&L.edge){var e=L.edge,r=dir*Math.PI/180,x=50+Math.cos(r)*60,y=50+Math.sin(r)*60;e.style.background="radial-gradient(circle at "+x+"% "+y+"%,rgba(255,30,30,.85),transparent 48%)";e.classList.remove("go");void e.offsetWidth;e.classList.add("go")}
};

/* ---------- floating text, count-up, pop ---------- */
F.float=function(text,x,y,o){
  if(!L.floats)return;o=o||{};ST.floats++;var f=el("div","feel-float"+(o.kind==="crit"?" crit":"")+(o.cls?" "+o.cls:""),String(text));
  var col={damage:"#ff5a5a",score:"#fff",crit:"#ffd23f",heal:"#5af0a0",xp:"#7ad7ff",coin:"#ffd23f"}[o.kind||"score"];
  f.style.left=x+"px";f.style.top=y+"px";f.style.setProperty("--fc",o.color||col);if(o.size)f.style.setProperty("--fs",o.size+"px");
  f.style.setProperty("--dx",(o.dx!=null?o.dx:rnd(-24,24))+"px");f.style.setProperty("--ms",(o.ms||900)+"ms");
  L.floats.appendChild(f);setTimeout(function(){f.remove()},(o.ms||900)+60);
};
F.count=function(e,from,to,ms,fmt){ST.counts++;fmt=fmt||K.fmt||String;ms=QA?30:ms||600;var t0=now();(function s(){var k=clamp((now()-t0)/ms,0,1),v=from+(to-from)*(1-Math.pow(1-k,3));e.textContent=fmt(Math.round(v));if(k<1)requestAnimationFrame(s)})()};
F.pop=function(e){if(!e)return;e.classList.remove("feel-pop");void e.offsetWidth;e.classList.add("feel-pop")};

/* ---------- combo ---------- */
var cmb={n:0,t:0,win:1.8,timer:0};
var TIERS=[[0,"#ffffff","COMBO"],[5,"#7ad7ff","NICE"],[10,"#ffd23f","GREAT"],[20,"#ff9a3d","AMAZING"],[35,"#ff5ab1","INSANE"],[60,"#b88cff","LEGENDARY"]];
F.combo={
  get n(){return cmb.n},
  hit:function(x,y,o){
    o=o||{};cmb.n++;ST.combos++;ST.maxCombo=Math.max(ST.maxCombo,cmb.n);if(o.window)cmb.win=o.window;
    clearTimeout(cmb.timer);cmb.timer=setTimeout(F.combo.reset,cmb.win*1000);
    if(L.combo&&cmb.n>=2){var tier=TIERS[0];TIERS.forEach(function(t){if(cmb.n>=t[0])tier=t});
      L.combo.classList.add("on");L.combo.style.setProperty("--cc",tier[1]);var b=L.combo.querySelector("b");b.textContent="x"+cmb.n;L.combo.querySelector("i").textContent=tier[2];
      b.classList.remove("bump");void b.offsetWidth;b.classList.add("bump");
      var u=L.combo.querySelector("u");u.style.transition="none";u.style.transform="scaleX(1)";void u.offsetWidth;u.style.transition="transform "+cmb.win+"s linear";u.style.transform="scaleX(0)";
      if(x!=null)F.float("+"+cmb.n,x,y-14,{kind:"score",color:tier[1]});
      F.sfx("combo",{pitch:Math.pow(2,Math.min(cmb.n-2,12)/12)});if(cmb.n%5===0){F.haptic("combo");if(x!=null)F.fx.burst(x,y,"stars",{n:8,color:tier[1]})}}
    return cmb.n;
  },
  reset:function(){var was=cmb.n;cmb.n=0;clearTimeout(cmb.timer);if(L.combo)L.combo.classList.remove("on");if(was>=8)F.sfx("whoosh",{vol:.5})}
};

/* ---------- banners, rewards, achievements, progression ---------- */
F.banner=function(title,sub,o){
  if(!L.layer)return;o=o||{};ST.banners++;var old=L.layer.querySelector(".feel-banner");if(old)old.remove();var b=el("div","feel-banner");b.style.setProperty("--bc",o.color||"#ffd23f");b.style.setProperty("--ms",(o.ms||1700)+"ms");
  b.appendChild(el("h2",null,title));if(sub)b.appendChild(el("p",null,sub));L.layer.appendChild(b);setTimeout(function(){b.remove()},(o.ms||1700)+80);
  if(o.sound!==false)F.sfx(o.sfx||"levelup");F.haptic(o.haptic||"success");
  if(o.confetti!==false){var r=K.root.getBoundingClientRect();F.fx.burst(r.width/2,r.height*.4,"confetti",{n:o.n||60})}
};
F.reward=function(o,from,to,done){
  o=o||{};var n=o.n||8,kind=o.kind||"coin",a=Array.isArray(from)?from:F.xy(from),b=Array.isArray(to)?to:F.xy(to);ST.rewards++;
  for(var i=0;i<n;i++)(function(i){var d=el("div","feel-fly "+kind);d.style.left="0";d.style.top="0";if(o.color)d.style.setProperty("--fc",o.color);
    var ox=rnd(-46,46),oy=rnd(-46,46),dur=QA?40:520+i*40;d.style.transform="translate("+a[0]+"px,"+a[1]+"px) scale(.4)";L.layer.appendChild(d);
    setTimeout(function(){d.style.transition="transform .28s cubic-bezier(.2,.9,.3,1)";d.style.transform="translate("+(a[0]+ox)+"px,"+(a[1]+oy)+"px) scale(1)";
      setTimeout(function(){d.style.transition="transform "+(dur/1000)+"s cubic-bezier(.5,0,.8,.4),opacity .1s "+(dur/1000)+"s";d.style.transform="translate("+b[0]+"px,"+b[1]+"px) scale(.6)";
        setTimeout(function(){d.remove();F.sfx(kind==="gem"?"pickup":"coin",{pitch:1+i*.05,vol:.6});if(i%2===0)F.haptic("selection");if(i===n-1){if(typeof to!=="object"||!Array.isArray(to))F.pop(to);if(done)done()}},dur)},300)},i*30)})(i);
};
var achStore=K.store("sailor-feel-ach-"+(SPEC.id||SPEC.title||"game"));
F.achieve=function(id,title,desc,icon){
  var got=achStore.get()||{};if(got[id])return false;got[id]=1;achStore.set(got);ST.achievements++;if(!L.layer)return true;
  var a=el("div","feel-ach");var ic=el("div","ic",icon||"★");var tx=el("div");tx.appendChild(el("b",null,title));if(desc)tx.appendChild(el("span",null,desc));a.appendChild(ic);a.appendChild(tx);L.layer.appendChild(a);
  F.sfx("unlock");F.haptic("success");var r=K.root.getBoundingClientRect();F.fx.burst(r.width/2,40,"stars",{n:10});setTimeout(function(){a.remove()},3500);return true;
};
var xpStore=K.store("sailor-feel-xp-"+(SPEC.id||SPEC.title||"game"));
var XP=xpStore.get()||{xp:0,lvl:1,streak:0,last:""};
function need(l){return Math.round(60*Math.pow(l,1.45))}
F.progress={
  get:function(){return {xp:XP.xp,level:XP.lvl,next:need(XP.lvl),streak:XP.streak}},
  xp:function(n,x,y){ST.xp+=n;XP.xp+=n;if(x!=null)F.float("+"+n+" XP",x,y,{kind:"xp"});var up=false;while(XP.xp>=need(XP.lvl)){XP.xp-=need(XP.lvl);XP.lvl++;up=true}xpStore.set(XP);if(up)F.banner("Level "+XP.lvl,"Level up!",{color:"#7ad7ff"});return up},
  streak:function(){var d=new Date().toISOString().slice(0,10);if(XP.last===d)return {streak:XP.streak,isNew:false};var y=new Date(Date.now()-864e5).toISOString().slice(0,10);XP.streak=XP.last===y?XP.streak+1:1;XP.last=d;xpStore.set(XP);return {streak:XP.streak,isNew:true}}
};

/* ---------- screen transitions ---------- */
F.transition=function(type,ms,mid,color){
  return new Promise(function(res){
    if(!K.root){try{mid&&mid()}catch(e){}return res()}
    ST.transitions++;ms=QA?50:(ms||340);var t=el("div","feel-tr "+(type||"fade"));t.style.setProperty("--ms",ms+"ms");if(color)t.style.setProperty("--tc",color);K.root.appendChild(t);
    void t.offsetWidth;requestAnimationFrame(function(){t.classList.add("in")});
    F.sfx("swoosh",{vol:.6});
    setTimeout(function(){try{mid&&mid()}catch(e){console.error(e)}t.classList.remove("in");t.classList.add("out");setTimeout(function(){t.remove();res()},ms+30)},ms+30);
  });
};

/* ---------- captions ---------- */
var capT=0;
F.caption=function(text,who){if(!S.captions||!L.layer)return;ST.captions++;var c=L.layer.querySelector(".feel-cap");if(c)c.remove();c=el("div","feel-cap",(who?who+": ":"")+text);L.layer.appendChild(c);clearTimeout(capT);capT=setTimeout(function(){c.remove()},Math.max(1800,text.length*55))};

/* ---------- tutorial coach marks ---------- */
F.tutorial=function(steps,o){
  o=o||{};return new Promise(function(res){
    if(!K.root||!steps||!steps.length)return res();ST.tutorial++;var i=0,root=el("div","feel-coach"),dim=el("div","dim"),ring=el("div","ring"),bub=el("div","bubble"),skip=el("button","skip","Skip");
    root.appendChild(dim);root.appendChild(ring);root.appendChild(bub);root.appendChild(skip);K.root.appendChild(root);
    function done(){root.remove();res()}
    function show(){
      if(i>=steps.length)return done();var s=steps[i],r=K.root.getBoundingClientRect(),target=s.at&&typeof s.at==="string"?K.root.querySelector(s.at):null,box;
      if(target){var tr=target.getBoundingClientRect();box={x:tr.left-r.left-8,y:tr.top-r.top-8,w:tr.width+16,h:tr.height+16}}else if(Array.isArray(s.at)){box={x:s.at[0]-34,y:s.at[1]-34,w:68,h:68}}else box=null;
      if(box){ring.style.display="block";ring.style.left=box.x+"px";ring.style.top=box.y+"px";ring.style.width=box.w+"px";ring.style.height=box.h+"px";
        dim.style.clipPath="polygon(evenodd,0 0,100% 0,100% 100%,0 100%,0 0,"+box.x+"px "+box.y+"px,"+box.x+"px "+(box.y+box.h)+"px,"+(box.x+box.w)+"px "+(box.y+box.h)+"px,"+(box.x+box.w)+"px "+box.y+"px,"+box.x+"px "+box.y+"px)";
        dim.style.pointerEvents="none";
        if(box.y>r.height/2){bub.style.top="auto";bub.style.bottom=(r.height-box.y+16)+"px"}else{bub.style.bottom="auto";bub.style.top=(box.y+box.h+16)+"px"}}
      else{ring.style.display="none";dim.style.clipPath="none";dim.style.pointerEvents="auto";bub.style.bottom="auto";bub.style.top="34%"}
      bub.innerHTML="";bub.appendChild(document.createTextNode(s.text));bub.appendChild(el("small",null,(i+1)+" / "+steps.length+(s.until?"":"  ·  tap to continue")));
      bub.style.animation="none";void bub.offsetWidth;bub.style.animation="";F.sfx("pop",{vol:.7});ST.hints++;
    }
    function nxt(){i++;show()}
    root.addEventListener("pointerdown",function(e){if(e.target===skip)return;var s=steps[i];if(s&&s.until)return;nxt()});
    skip.addEventListener("click",function(e){e.stopPropagation();done()});
    var poll=setInterval(function(){var s=steps[i];if(!s){clearInterval(poll);return}if(s.until&&s.until()){nxt()}if(!root.parentNode)clearInterval(poll)},200);
    show();
  });
};
F.hint=function(text,x,y){ST.hints++;F.float(text,x,y,{kind:"score",ms:2600,size:14,dy:24,dx:0,cls:"hint"})};

/* ======================================================================
   SETTINGS PANEL + ACCESSIBILITY
   ====================================================================== */
function applyA11y(){
  var r=K.root;if(!r)return;r.classList.toggle("reduce-motion",!!S.reduce);r.classList.toggle("hc",!!S.contrast);r.style.setProperty("--ts",S.text);
  if(r.__feelA11yBase==null)r.__feelA11yBase=r.style.filter;
  var f={none:"",protan:"url(#feel-protan)",deutan:"url(#feel-deutan)",tritan:"url(#feel-tritan)"}[S.cb]||"";r.style.filter=(r.__feelA11yBase+" "+f).trim();
  if(f&&!document.getElementById("feel-cb")){var d=el("div");d.id="feel-cb";d.style.cssText="position:absolute;width:0;height:0;overflow:hidden";d.innerHTML='<svg><defs>'+
    '<filter id="feel-protan"><feColorMatrix type="matrix" values="0.567 0.433 0 0 0  0.558 0.442 0 0 0  0 0.242 0.758 0 0  0 0 0 1 0"/></filter>'+
    '<filter id="feel-deutan"><feColorMatrix type="matrix" values="0.625 0.375 0 0 0  0.7 0.3 0 0 0  0 0.3 0.7 0 0  0 0 0 1 0"/></filter>'+
    '<filter id="feel-tritan"><feColorMatrix type="matrix" values="0.95 0.05 0 0 0  0 0.433 0.567 0 0  0 0.475 0.525 0 0  0 0 0 1 0"/></filter></defs></svg>';document.body.appendChild(d)}
}
F.applySettings=function(){applyVolumes();applyA11y();saveSettings()};
function slider(label,key,body){
  var row=el("div","setting col"),l=el("div","lbl"),v=el("em"),r=el("input","feel-range");l.appendChild(el("span",null,label));l.appendChild(v);
  r.type="range";r.min=0;r.max=100;r.step=5;r.value=Math.round(S[key]*(key==="shake"?50:100));r.setAttribute("aria-label",label);
  function sync(){var p=+r.value;v.textContent=p+"%";r.style.setProperty("--p",p+"%")}
  r.addEventListener("input",function(){S[key]=key==="shake"?r.value/50:r.value/100;sync();F.applySettings();if(key==="sfx")F.sfx("pop");if(key==="shake")F.shake(8,200);if(key==="music"&&!M.on&&S.music>0)F.music.play(F.defaultMood())});
  sync();row.appendChild(l);row.appendChild(r);body.appendChild(row);
}
function toggle(label,key,body,after){
  var row=el("div","setting");row.appendChild(el("span",null,label));var sw=el("button","switch");sw.setAttribute("role","switch");sw.setAttribute("aria-label",label);sw.setAttribute("aria-checked",S[key]?"true":"false");
  sw.addEventListener("click",function(){S[key]=!S[key];sw.setAttribute("aria-checked",S[key]?"true":"false");F.applySettings();F.sfx("click");if(key==="haptics")F.haptic("medium");if(after)after()});row.appendChild(sw);body.appendChild(row);return sw;
}
function seg(label,key,opts,body){
  var row=el("div","setting col");row.appendChild(el("div","lbl")).appendChild(el("span",null,label));var g=el("div","feel-seg");
  opts.forEach(function(o){var b=el("button",null,o[1]);b.setAttribute("aria-pressed",String(S[key]===o[0]));b.addEventListener("click",function(){S[key]=o[0];[].forEach.call(g.children,function(c){c.setAttribute("aria-pressed","false")});b.setAttribute("aria-pressed","true");F.applySettings();F.sfx("click")});g.appendChild(b)});
  row.appendChild(g);body.appendChild(row);
}
F.settingsPanel=function(o){
  o=o||{};ST.settingsOpened++;var body=el("div");
  /* first row stays the master sound switch (the platform's tests and players rely on it) */
  var row=el("div","setting");row.appendChild(el("span",null,"Sound"));var sw=el("button","switch");sw.setAttribute("role","switch");sw.setAttribute("aria-label","Sound");sw.setAttribute("aria-checked",S.muted?"false":"true");
  sw.addEventListener("click",function(){S.muted=!S.muted;sw.setAttribute("aria-checked",S.muted?"false":"true");K.setSound(!S.muted);F.applySettings();if(o.onSound)o.onSound(!S.muted)});row.appendChild(sw);body.appendChild(row);
  slider("Music","music",body);slider("Effects","sfx",body);slider("Ambient","ambient",body);slider("Voice","voice",body);
  body.appendChild(el("div","feel-sec","Feel"));toggle("Haptics","haptics",body);slider("Screen shake","shake",body);toggle("Reduce motion","reduce",body);toggle("Captions","captions",body);
  body.appendChild(el("div","feel-sec","Accessibility"));seg("Text size","text",[[.9,"A-"],[1,"A"],[1.2,"A+"],[1.4,"A++"]],body);toggle("High contrast","contrast",body);
  seg("Color vision","cb",[["none","Normal"],["protan","Protan"],["deutan","Deutan"],["tritan","Tritan"]],body);
  var btns=[{label:"Done"}];
  if(o.onReset)btns.push({label:"Reset progress",ghost:true,onClick:function(){K.modal({title:"Reset progress?",text:"This erases everything in "+(SPEC.title||"this game")+". It can't be undone.",buttons:[{label:"Keep playing"},{label:"Erase and restart",ghost:true,onClick:o.onReset}]})}});
  return _modal({title:"Settings",body:body,buttons:btns,_settings:true});
};
F.pauseMenu=function(o){
  o=o||{};ST.pauses++;K.paused=true;F.music.intensity(.2);
  _modal({title:"Paused",text:o.text||"Take a breather.",buttons:[{label:"Resume",onClick:function(){K.paused=false;F.music.intensity(.55);if(o.onResume)o.onResume()}},{label:"Settings",ghost:true,keep:false,onClick:function(){K.paused=false;F.settingsPanel(o)}}].concat(o.onRestart?[{label:"Restart",ghost:true,onClick:function(){K.paused=false;o.onRestart()}}]:[])});
};
F.defaultMood=function(){return (SPEC.audio&&SPEC.audio.mood)||(window.__FEEL_DEFAULTS__&&window.__FEEL_DEFAULTS__.mood)||"adventure"};

/* ======================================================================
   KIT INTEGRATION: every genre gets the layer without changing its code
   ====================================================================== */
var _mount=K.mount,_modal=K.modal,_loop=K.loop,_setSound=K.setSound;
K.mount=function(app){_mount(app);mountLayers();return app};
K.loop=function(fn){return _loop(function(dt){fn(dt*F.timeScale)})};
K.setSound=function(v){S.muted=!v;_setSound(v);applyVolumes();saveSettings()};K.soundOn=function(){return !S.muted};
_setSound(!S.muted);
K.settings=function(o){F.settingsPanel(o)};
K.bridge.haptic=function(kind){F.haptic(typeof kind==="string"?kind:"light")};
var WIN=/win|cleared|complete|victory|nice|great|perfect|new best|welcome back|unlocked|you did/i,LOSE=/lose|lost|game over|out of|tumbled|failed|crash|try again|wiped|defeat|time'?s up|no more/i;
K.modal=function(o){
  var s=_modal(o);if(!o||o._settings)return s;
  var t=(o.title||"")+" "+(o.text||"");
  try{var r=K.root.getBoundingClientRect();
    if(o.stars!=null&&o.stars>0||WIN.test(t)&&!LOSE.test(t)){F.sfx("success");F.haptic("success");F.fx.burst(r.width/2,r.height*.28,"confetti",{n:o.stars===3?90:60});F.music.duck(1400)}
    else if(LOSE.test(t)||o.stars===0){F.sfx("fail");F.haptic("error");F.shake(6,240);F.music.duck(1200)}
    else F.sfx("pop",{vol:.6})}catch(e){}
  return s;
};
K.sound={
  tap:function(){F.sfx("tap",{pitch:rnd(.95,1.08)})},good:function(){F.sfx("pickup")},bad:function(){F.sfx("error")},win:function(){F.sfx("success")},lose:function(){F.sfx("fail")},
  pop:function(n){F.sfx("combo",{pitch:Math.pow(2,Math.min(n||0,10)/12),vol:.7})},flap:function(){F.sfx("swipe",{vol:.5})},coin:function(){F.sfx("coin")},flip:function(){F.sfx("click",{vol:.7})}
};
/* press feedback + sound + haptic on every button; tap ripple everywhere */
var PRESS="button,.btn,.chip,.tab,.row,[role=button],.card.tap,.cell";
document.addEventListener("pointerdown",function(e){
  var a=resume();if(a)firstGesture();
  var t=e.target&&e.target.closest&&e.target.closest(PRESS);
  if(t&&!t.disabled&&!t.closest(".feel-coach")){F.sfx("click",{vol:.8});F.haptic("selection");t.classList.remove("feel-press");void t.offsetWidth;t.classList.add("feel-press")}
  if(F.autoRipple&&fxc&&!S.reduce){var r=K.root.getBoundingClientRect();PRE.ring(e.clientX-r.left,e.clientY-r.top,{color:"rgba(255,255,255,.7)",r:26,life:.32,lw:2.5});kick()}
},true);
var started=false;
function firstGesture(){
  if(started)return;started=true;
  setTimeout(function(){
    if(F.noAuto||M.on||S.muted)return;var d=window.__FEEL_DEFAULTS__||SPEC.audio||{};
    if(S.music>0)F.music.play(F.defaultMood(),{intensity:.5});
    if(d.ambient&&d.ambient!=="none"&&S.ambient>0)F.ambient.play(d.ambient,.8);
  },QA?0:350);
}
document.addEventListener("keydown",function(){resume();firstGesture()},true);
F.ready=function(){return !!AC};
F.mute=function(v){K.setSound(!v)};
})();
