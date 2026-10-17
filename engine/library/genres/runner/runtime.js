/* Sailor runner runtime v1.0 (flap and jump modes) */
(function(){
"use strict";
var K=window.Kit,SPEC=K.SPEC,G=SPEC.game,RUN=window.RUN,el=K.el;
var W=RUN.W,H=RUN.H,GT=RUN.GT,STEP=1/120,FLAP=RUN.Sim.FLAP,JUMP=RUN.Sim.JUMP;
var pal=SPEC.theme.palette;
var app=document.getElementById("app");K.mount(app);
var store=K.store("sailor:"+SPEC.id);
function fresh(){var o={v:1,best:0,coins:0,runs:0,owned:{},skin:G.skins[0].id,sound:true};o.owned[G.skins[0].id]=1;return o}
var S=Object.assign(fresh(),store.get()||{});K.setSound(S.sound);
function save(){store.set(S)}
var IAP=SPEC.monetization.iap||[],AD=!!(SPEC.monetization.rewardedAd&&SPEC.monetization.rewardedAd.enabled);

/* ---------- colors + icons for the canvas ---------- */
function rgb(h){var n=parseInt(h.slice(1),16);return [(n>>16)&255,(n>>8)&255,n&255]}
function mix(a,b,t){var x=rgb(a),y=rgb(b);return "#"+[0,1,2].map(function(i){return Math.round(x[i]+(y[i]-x[i])*t).toString(16).padStart(2,"0")}).join("")}
var C={sky:pal.bg,sky2:mix(pal.bg,pal.scene,0.5),hill1:mix(pal.scene,pal.bg,0.6),hill2:mix(pal.scene,pal.bg,0.3),ground:pal.scene,edge:mix(pal.scene,pal.ink,0.35),ink:pal.ink,o1:pal.art1,o2:pal.art2,o3:pal.art3};
var imgs={};
function iconImg(id){
  if(imgs[id])return imgs[id];
  var art=K.ART[id]||K.ART.star,vars={"--c1":pal.art1,"--c2":pal.art2,"--c3":pal.art3,"--ink":pal.ink,"--bg":pal.bg};
  var svg=art.replace(/var\((--[a-z0-9]+)\)/g,function(m,n){return vars[n]||"#000"});
  var im=new Image();im.src="data:image/svg+xml;charset=utf-8,"+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="128" height="128">'+svg+"</svg>");
  return (imgs[id]=im);
}
Object.keys(K.ART).forEach(iconImg);

/* ---------- state ---------- */
var sim=null,state="menu",acc=0,idle=0,revived=false,runCoins=0;
function skinIcon(){var s=G.skins.filter(function(x){return x.id===S.skin})[0]||G.skins[0];return s.icon}

/* ---------- DOM ---------- */
var sc=el("div","screen run"),stage=el("div","stage"),cv=document.createElement("canvas");
cv.setAttribute("role","img");cv.setAttribute("aria-label",SPEC.title+" game");
stage.appendChild(cv);
var hud=el("div","hud");
var coinChip=el("div","hcoin");coinChip.innerHTML=K.svg(G.coin.icon)+'<b class="cnum">0</b>';
var scoreEl=el("div","hscore","0");scoreEl.setAttribute("aria-live","off");
var gear=el("button","iconbtn");gear.setAttribute("aria-label","Settings");gear.innerHTML=K.ui("gear");
hud.appendChild(coinChip);hud.appendChild(scoreEl);hud.appendChild(gear);stage.appendChild(hud);
var hint=el("div","hint");hint.setAttribute("data-fit","");hint.hidden=true;stage.appendChild(hint);
var menu=el("div","menu");stage.appendChild(menu);
sc.appendChild(stage);app.appendChild(sc);

function resize(){
  var w=stage.clientWidth,h=stage.clientHeight,s=Math.min(w/W,h/H),dpr=Math.min(2,window.devicePixelRatio||1);
  var hc=Math.max(H,h/s);cv.style.width=W*s+"px";cv.style.height=hc*s+"px";cv.width=Math.round(W*s*dpr);cv.height=Math.round(hc*s*dpr);cv._s=s*dpr;cv._hc=hc;
}
window.addEventListener("resize",resize);
function buildMenu(){
  menu.innerHTML="";menu.hidden=false;
  var card=el("div","mcard");
  var h=el("h1","mtitle",SPEC.title);h.setAttribute("data-fit","");card.appendChild(h);
  var hero=el("div","mhero");hero.innerHTML=K.svg(skinIcon());card.appendChild(hero);
  card.appendChild(el("p","mbest",S.best?"Best "+S.best:"Tap to play"));
  var play=el("button","btn big");play.dataset.id="play";play.textContent="Play";play.addEventListener("click",function(e){e.stopPropagation();startRun()});card.appendChild(play);
  var row=el("div","mrow");
  var sk=el("button","chip");sk.dataset.id="skins";sk.innerHTML=K.svg(skinIcon())+"<span>Skins</span>";sk.addEventListener("click",function(e){e.stopPropagation();openSkins()});row.appendChild(sk);
  if(IAP.length){var st=el("button","chip");st.dataset.id="store";st.innerHTML=K.ui("store")+"<span>Store</span>";st.addEventListener("click",function(e){e.stopPropagation();openStore()});row.appendChild(st)}
  card.appendChild(row);menu.appendChild(card);
}
function hudUpdate(){scoreEl.hidden=state==="menu";scoreEl.textContent=sim?sim.score:0;coinChip.querySelector(".cnum").textContent=S.coins+runCoins}
function setHint(t){if(t){hint.textContent=t;hint.hidden=false}else hint.hidden=true}

/* ---------- run lifecycle ---------- */
function newRun(){sim=new RUN.Sim(G.mode,G.difficulty,K.seed());acc=0;revived=false;runCoins=0;hudUpdate()}
function startRun(){
  newRun();state="ready";menu.hidden=true;setHint(G.messages.tapHint);hudUpdate();
  K.bridge.track("run_start",{});
}
function action(){
  if(K.modalOpen())return;
  if(state==="ready"){state="run";setHint(null);sim.input();handle()}
  else if(state==="run"){sim.input();handle()}
}
function handle(){
  var ev=sim.drain();
  for(var i=0;i<ev.length;i++){
    var e=ev[i];
    if(e==="flap")K.sound.flap();
    else if(e==="score"){K.sound.pop(1);hudUpdate();milestone(sim.score)}
    else if(e==="coin"){runCoins++;K.sound.coin();hudUpdate()}
    else if(e==="die")die();
  }
}
function milestone(n){(G.milestones||[]).forEach(function(m){if(m.score===n)K.toast(m.message)})}
function die(){
  state="dead";K.sound.lose();K.bridge.haptic();
  var isBest=sim.score>S.best;if(isBest)S.best=sim.score;
  S.coins+=runCoins;runCoins=0;S.runs++;save();hudUpdate();
  K.bridge.track("run_end",{score:sim.score,best:S.best});
  K.wait(480).then(function(){if(state==="dead")gameOver(isBest)});
}
function gameOver(isBest){
  var b=[{id:"play",label:"Play again",onClick:function(){startRun()}}];
  if(AD&&!revived&&sim.score>=3)b.push({id:"revive",label:"Revive (watch an ad)",keep:true,ghost:true,onClick:function(){K.watchAd(function(){K.closeModal();revived=true;sim.revive();state="run";acc=0;handle()},"revive")}});
  b.push({id:"skins",label:"Skins",ghost:true,onClick:function(){openSkins(function(){gameOver(isBest)})}});
  b.push({id:"home",label:"Main menu",ghost:true,onClick:toMenu});
  K.modal({art:skinIcon(),title:isBest&&sim.score>0?"New best!":G.messages.gameOver,text:isBest&&sim.score>0?G.messages.gameOver:"Best "+S.best,big:String(sim.score),buttons:b});
}
function toMenu(){state="menu";sim=null;setHint(null);hudUpdate();buildMenu()}

/* ---------- shops ---------- */
function openSkins(back){
  var body=el("div","skins");
  G.skins.forEach(function(s){
    var b=el("button","skin"),owned=!!S.owned[s.id],eq=S.skin===s.id;
    b.dataset.skin=s.id;if(eq)b.classList.add("eq");
    b.innerHTML='<span class="sk-ic">'+K.svg(s.icon)+'</span><b></b><span class="sk-st"></span>';
    b.querySelector("b").textContent=s.name;
    b.querySelector(".sk-st").textContent=eq?"Equipped":owned?"Owned":s.cost+" coins";
    b.addEventListener("click",function(){
      if(!owned){if(S.coins<s.cost){K.toast("Not enough coins yet. You have "+S.coins+".");K.sound.bad();return}S.coins-=s.cost;S.owned[s.id]=1;K.sound.coin()}
      S.skin=s.id;save();hudUpdate();K.closeModal();openSkins(back);
    });
    body.appendChild(b);
  });
  var cn=el("p","skcoins");cn.innerHTML=K.svg(G.coin.icon)+"<b>"+S.coins+"</b> "+G.coin.name;
  K.modal({title:"Skins",body:(function(){var w=el("div");w.appendChild(cn);w.appendChild(body);return w})(),buttons:[{id:"done",label:"Done",onClick:function(){if(state==="menu")buildMenu();if(back)back()}}]});
}
function openStore(){K.storeModal(IAP,function(it){S.coins+=it.grant.amount;save();hudUpdate();K.bridge.track("iap_grant",{id:it.id})})}

/* ---------- drawing ---------- */
function rr(ctx,x,y,w,h,r){r=Math.min(r,w/2,h/2);ctx.beginPath();ctx.moveTo(x+r,y);ctx.arcTo(x+w,y,x+w,y+h,r);ctx.arcTo(x+w,y+h,x,y+h,r);ctx.arcTo(x,y+h,x,y,r);ctx.arcTo(x,y,x+w,y,r);ctx.closePath()}
function stripes(ctx,x,y,w,h){ctx.save();rr(ctx,x,y,w,h,6);ctx.clip();ctx.strokeStyle="rgba(255,255,255,.32)";ctx.lineWidth=6;for(var k=-h;k<w+h;k+=18){ctx.beginPath();ctx.moveTo(x+k,y+h);ctx.lineTo(x+k+h,y);ctx.stroke()}ctx.restore()}
function spikes(ctx,x,y,w,dir){ctx.fillStyle=C.o2;ctx.strokeStyle=C.ink;ctx.lineWidth=2.5;var n=Math.max(2,Math.round(w/16)),sw=w/n;for(var i=0;i<n;i++){ctx.beginPath();ctx.moveTo(x+i*sw,y);ctx.lineTo(x+i*sw+sw/2,y+dir*16);ctx.lineTo(x+(i+1)*sw,y);ctx.closePath();ctx.fill();ctx.stroke()}}
function drawScene(ctx,t){
  var g=ctx.createLinearGradient(0,0,0,GT);g.addColorStop(0,C.sky);g.addColorStop(1,C.sky2);ctx.fillStyle=g;ctx.fillRect(0,0,W,GT+2);
  var sc0=(sim?sim.scroll:0)+idle;
  ctx.fillStyle="rgba(255,255,255,.55)";
  for(var i=0;i<4;i++){var cx=((i*140-sc0*0.12)%(W+120)+W+120)%(W+120)-60,cy=70+i*52;ctx.beginPath();ctx.ellipse(cx,cy,34,12,0,0,6.3);ctx.ellipse(cx+20,cy-8,22,10,0,0,6.3);ctx.fill()}
  ctx.fillStyle=C.hill1;ctx.beginPath();ctx.moveTo(0,GT);for(var x=0;x<=W;x+=8)ctx.lineTo(x,GT-70-26*Math.sin((x+sc0*0.2)/58));ctx.lineTo(W,GT);ctx.fill();
  ctx.fillStyle=C.hill2;ctx.beginPath();ctx.moveTo(0,GT);for(var x2=0;x2<=W;x2+=8)ctx.lineTo(x2,GT-34-18*Math.sin((x2+sc0*0.45)/40+2));ctx.lineTo(W,GT);ctx.fill();
}
function drawObstacles(ctx,t){
  if(!sim)return;var style=G.obstacleStyle;
  sim.obs.forEach(function(o){
    if(G.mode==="flap"){
      var top=o.gapY-o.gap/2,bot=o.gapY+o.gap/2;
      [[0,top,-1],[bot,GT-bot,1]].forEach(function(p){
        ctx.fillStyle=C.o1;ctx.strokeStyle=C.ink;ctx.lineWidth=3;rr(ctx,o.x,p[0]-(p[2]<0?20:0),o.w,p[1]+(p[2]<0?20:0),8);ctx.fill();ctx.stroke();
        if(style==="striped")stripes(ctx,o.x,p[0]-(p[2]<0?20:0),o.w,p[1]+(p[2]<0?20:0));
        ctx.fillStyle=C.o3;ctx.globalAlpha=.35;ctx.fillRect(o.x+9,p[2]<0?0:p[0]+26,8,p[2]<0?top-26:GT-bot-26);ctx.globalAlpha=1;
        var cy=p[2]<0?top-22:bot;ctx.fillStyle=C.o2;rr(ctx,o.x-5,cy,o.w+10,22,7);ctx.fill();ctx.stroke();
        if(style==="spiky")spikes(ctx,o.x-2,p[2]<0?top:bot,o.w+4,p[2]<0?1:-1);
      });
      if(o.coin&&!o.taken)drawCoin(ctx,o.x+o.w/2,o.gapY,t);
    }else{
      var y=GT-o.hgt;
      ctx.fillStyle=C.o1;ctx.strokeStyle=C.ink;ctx.lineWidth=3;rr(ctx,o.x,y,o.w,o.hgt,8);ctx.fill();ctx.stroke();
      if(style==="striped")stripes(ctx,o.x,y,o.w,o.hgt);
      ctx.fillStyle=C.o3;ctx.globalAlpha=.35;ctx.fillRect(o.x+7,y+8,6,o.hgt-16);ctx.globalAlpha=1;
      if(style==="spiky")spikes(ctx,o.x,y,o.w,-1);
      if(o.coin&&!o.taken)drawCoin(ctx,o.x+o.w/2,GT-o.hgt-58,t);
    }
  });
}
function drawCoin(ctx,x,y,t){var im=iconImg(G.coin.icon),b=Math.sin(t*5+x*0.05)*3;if(im.complete&&im.naturalWidth)ctx.drawImage(im,x-14,y-14+b,28,28)}
function drawGround(ctx){
  var sc0=sim?sim.scroll:idle;
  var bottom=cv._hc||H;ctx.fillStyle=C.ground;ctx.fillRect(0,GT,W,bottom-GT+2);ctx.fillStyle=C.edge;ctx.fillRect(0,GT,W,6);
  ctx.fillStyle="rgba(0,0,0,.10)";for(var x=-(sc0%36);x<W;x+=36)ctx.fillRect(x,GT+22,18,5);for(var x3=-(sc0%72)-18;x3<W;x3+=72)ctx.fillRect(x3,GT+54,26,5);
}
function drawHero(ctx,t){
  var im=iconImg(skinIcon());if(!(im.complete&&im.naturalWidth))return;
  var blink=sim&&sim.inv>0&&Math.floor(t*12)%2===0;if(blink)return;
  if(G.mode==="flap"){
    var y=sim&&state!=="menu"?sim.y:H*0.42+Math.sin(t*3)*8,rot=sim&&state==="run"||state==="dead"?Math.max(-0.45,Math.min(0.8,sim.vy/800)):0;
    ctx.save();ctx.translate(FLAP.x,y);ctx.rotate(rot);ctx.drawImage(im,-26,-26,52,52);ctx.restore();
  }else{
    var h=sim?sim.h:0;
    ctx.fillStyle="rgba(0,0,0,.16)";ctx.beginPath();ctx.ellipse(JUMP.x,GT+3,18-Math.min(8,h/16),5,0,0,6.3);ctx.fill();
    var sq=sim&&sim.h<1&&state==="run"?Math.sin(t*22)*1.5:0;
    ctx.drawImage(im,JUMP.x-26,GT-h-50+sq,52,52);
  }
}
var t0=performance.now();
function draw(){
  var ctx=cv.getContext("2d"),s=cv._s;if(!s)return;
  ctx.setTransform(s,0,0,s,0,0);
  var t=(performance.now()-t0)/1000;
  drawScene(ctx,t);drawObstacles(ctx,t);drawGround(ctx);drawHero(ctx,t);
}

/* ---------- loop ---------- */
function stepOnce(){sim.step(STEP);handle()}
K.loop(function(dt){
  idle+=dt*40;
  if(!K.modalOpen()&&sim&&state==="run"){acc+=dt;var n=0;while(acc>=STEP&&n++<12){stepOnce();acc-=STEP}}
  draw();
});

/* ---------- input ---------- */
stage.addEventListener("pointerdown",function(e){if(e.target.closest("button")||state==="menu")return;e.preventDefault();action()});
document.addEventListener("keydown",function(e){if((e.code==="Space"||e.code==="ArrowUp")&&!e.target.closest("button")){e.preventDefault();action()}});
gear.addEventListener("click",function(e){e.stopPropagation();K.settings({onSound:function(v){S.sound=v;save()},onReset:function(){store.del();S=fresh();K.setSound(true);toMenu()}})});

K.hooks({
  spec:SPEC,get S(){return S},get sim(){return sim},get state(){return state},
  pause:function(v){K.paused=v},action:action,play:startRun,
  advance:function(sec,bot){var n=Math.round(sec/STEP);for(var i=0;i<n&&sim&&sim.alive;i++){if(bot&&RUN.botWants(sim))sim.input();stepOnce()}draw();return {score:sim.score,alive:sim.alive,state:state}},
  pixels:function(){var c=cv.getContext("2d"),d=c.getImageData(0,0,cv.width,cv.height).data,seen={},k=0;for(var i=0;i<d.length&&k<4000;i+=4*997){seen[d[i]+","+d[i+1]+","+d[i+2]]=1;k++}return Object.keys(seen).length},
  canvasRect:function(){var r=cv.getBoundingClientRect();return {x:r.x,y:r.y,w:r.width,h:r.height}}
});
resize();buildMenu();hudUpdate();
K.bridge.track("open",{});
})();
