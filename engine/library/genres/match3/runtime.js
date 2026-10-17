/* Sailor match-3 runtime v1.0 */
(function(){
"use strict";
var K=window.Kit,SPEC=K.SPEC,G=SPEC.game,M3=window.M3,el=K.el;
var app=document.getElementById("app");K.mount(app);
var store=K.store("sailor:"+SPEC.id);
function fresh(){return {v:1,unlocked:1,stars:{},best:{},bank:0,sound:true,tips:{}}}
var S=Object.assign(fresh(),store.get()||{});
K.setSound(S.sound);
function save(){store.set(S)}
var LV=G.levels,TILES=G.tiles,COLS=G.cols,ROWS=G.rows,N=COLS*ROWS;
var IAP=SPEC.monetization.iap||[],AD=!!(SPEC.monetization.rewardedAd&&SPEC.monetization.rewardedAd.enabled);
var screen=null,P=null;

function mountScreen(sc){if(screen&&screen.parentNode)screen.parentNode.removeChild(screen);screen=sc;app.appendChild(sc)}
function topBar(titleText,backFn){
  var top=el("div","top");
  if(backFn){var b=el("button","iconbtn");b.setAttribute("aria-label","Back to levels");b.innerHTML=K.ui("back");b.addEventListener("click",backFn);top.appendChild(b)}
  var h=el("h1","title",titleText);h.setAttribute("data-fit","");top.appendChild(h);
  if(!backFn&&IAP.length){var sb=el("button","iconbtn");sb.setAttribute("aria-label","Store");sb.innerHTML=K.ui("store");sb.addEventListener("click",openStore);top.appendChild(sb)}
  var gear=el("button","iconbtn");gear.setAttribute("aria-label","Settings");gear.innerHTML=K.ui("gear");gear.addEventListener("click",openSettings);top.appendChild(gear);
  return top;
}
function openSettings(){K.settings({onSound:function(v){S.sound=v;save()},onReset:function(){store.del();S=fresh();K.setSound(true);showMap()}})}
function openStore(){K.storeModal(IAP,function(it){S.bank+=it.grant.amount;save();K.bridge.track("iap_grant",{id:it.id})})}

/* ---------- level map ---------- */
function showMap(){
  stopPlay();
  var sc=el("div","screen map");
  sc.appendChild(topBar(SPEC.title));
  var hero=el("div","maphero");hero.innerHTML=K.svg(SPEC.theme.hero);
  var done=0;for(var k in S.stars)if(S.stars[k]>0)done++;
  var p=el("p",null,done>=LV.length?"Every level cleared":"Level "+Math.min(S.unlocked,LV.length)+" of "+LV.length);hero.appendChild(p);
  sc.appendChild(hero);
  var grid=el("div","lvgrid");
  LV.forEach(function(L,i){
    var locked=i+1>S.unlocked,b=el("button","lv"+(i+1===S.unlocked?" current":""));
    b.dataset.lv=i;b.disabled=locked;
    var st=S.stars[i]||0;
    b.setAttribute("aria-label",locked?"Level "+(i+1)+", locked":"Level "+(i+1)+(st?", "+st+" stars":""));
    if(locked)b.innerHTML='<span class="lock">'+K.ui("lock")+"</span>";
    else{b.appendChild(el("span","num",String(i+1)));var s=el("span","stars");for(var j=0;j<3;j++)s.innerHTML+=K.star(j<st);b.appendChild(s)}
    b.addEventListener("click",function(){startLevel(i)});
    grid.appendChild(b);
  });
  sc.appendChild(grid);
  mountScreen(sc);
}

/* ---------- play ---------- */
function startLevel(i){
  var L=JSON.parse(JSON.stringify(LV[i]));
  var rng=K.rng(K.seed()),b=new M3.Board(COLS,ROWS,TILES.length,rng);b.fill();
  P={i:i,L:L,b:b,moves:L.moves,total:L.moves,score:0,collected:0,busy:false,ended:false,sel:null,els:{},cell:40,drag:null,hintT:null,used:0};
  K.bridge.track("level_start",{level:i+1});
  buildPlay();
}
function stopPlay(){if(P){clearTimeout(P.hintT);window.removeEventListener("resize",layout)}P=null}
function buildPlay(){
  var sc=el("div","screen play");
  sc.appendChild(topBar("Level "+(P.i+1),function(){showMap()}));
  var hud=el("div","hud");
  var mv=el("div","stat");mv.innerHTML='<b class="mnum">0</b><span>moves</span>';hud.appendChild(mv);
  var goal=el("div","goal"),gl=P.L.goal;
  if(gl.type==="collect"){var t=TILES[gl.tile],ic=el("span","gico");ic.style.setProperty("--tbg",t.style.bg);ic.style.setProperty("--c1",t.style.c1);ic.style.setProperty("--c2",t.style.c2);ic.style.setProperty("--c3",t.style.c3);ic.innerHTML=K.svg(t.icon);goal.appendChild(ic)}
  var gm=el("div","gmain");gm.innerHTML='<div class="glabel"><span class="gtxt"></span><b class="gnum"></b></div><div class="bar"><i></i></div>';goal.appendChild(gm);hud.appendChild(goal);
  sc.appendChild(hud);
  var tip=el("div","tip");tip.hidden=true;sc.appendChild(tip);
  var wrap=el("div","boardwrap"),board=el("div","board");board.setAttribute("role","group");board.setAttribute("aria-label","Game board");
  wrap.appendChild(board);sc.appendChild(wrap);
  var foot=el("div","foot"),hb=el("button","chip");hb.dataset.id="hint";hb.textContent="Show a move";hb.addEventListener("click",showHint);foot.appendChild(hb);sc.appendChild(foot);
  mountScreen(sc);
  P.wrap=wrap;P.boardEl=board;P.tip=tip;P.hud={m:mv.querySelector(".mnum"),t:gm.querySelector(".gtxt"),n:gm.querySelector(".gnum"),bar:gm.querySelector(".bar i")};
  board.addEventListener("pointerdown",onDown);
  board.addEventListener("click",function(e){if(e.detail!==0)return;var t=e.target.closest(".tile");if(t)tapSelect(t._idx)});
  window.addEventListener("resize",layout);
  layout();
  P.b.cells.forEach(function(t,idx){makeTile(t,idx,0,false)});
  updateHud();
  if(P.i===0){showTip(G.tutorial[0])}else if(P.i===1&&!S.tips.t1){showTip(G.tutorial[1]);S.tips.t1=1;save()}
  scheduleHint();
}
function layout(){
  if(!P||!P.wrap)return;
  var w=P.wrap.clientWidth-16,h=P.wrap.clientHeight-16;
  var cell=Math.max(30,Math.floor(Math.min(w/COLS,h/ROWS)));
  P.cell=cell;P.boardEl.style.width=cell*COLS+"px";P.boardEl.style.height=cell*ROWS+"px";P.boardEl.style.setProperty("--cell",cell+"px");
  for(var id in P.els){var e=P.els[id];e.style.transition="none";pos(e,e._idx,0)}
  void P.boardEl.offsetWidth;for(var id2 in P.els)P.els[id2].style.transition="";
}
function pos(e,idx,dy){e.style.transform="translate("+((idx%COLS)*P.cell)+"px,"+((((idx/COLS)|0)*P.cell)+(dy||0))+"px)";e._idx=idx}
function makeTile(t,idx,dy,animateIn){
  var e=el("button","tile");e.type="button";e.dataset.id=t.id;e.dataset.s=t.s;e.dataset.t=t.t;
  var st=TILES[t.t].style;
  e.style.setProperty("--tbg",st.bg);e.style.setProperty("--c1",st.c1);e.style.setProperty("--c2",st.c2);e.style.setProperty("--c3",st.c3);
  e.innerHTML='<span class="face">'+K.svg(TILES[t.t].icon)+"</span>";
  e.setAttribute("aria-label",TILES[t.t].icon+(t.s?" special":"")+" tile");
  P.els[t.id]=e;P.boardEl.appendChild(e);
  if(animateIn){e.style.transition="none";pos(e,idx,dy);void e.offsetWidth;e.style.transition="";pos(e,idx,0)}else pos(e,idx,0);
  return e;
}
function updateHud(){
  var g=P.L.goal;P.hud.m.textContent=P.moves;
  if(g.type==="score"){P.hud.t.textContent="Score";P.hud.n.textContent=P.score+" / "+g.target;P.hud.bar.style.width=Math.min(100,P.score/g.target*100)+"%"}
  else{P.hud.t.textContent="Collect";P.hud.n.textContent=Math.min(P.collected,g.count)+" / "+g.count;P.hud.bar.style.width=Math.min(100,P.collected/g.count*100)+"%"}
}
function showTip(t){P.tip.textContent=t;P.tip.hidden=false}
function hideTip(){if(P&&P.tip)P.tip.hidden=true}

/* ---------- input ---------- */
function onDown(e){
  if(!P||P.busy||P.ended)return;
  var t=e.target.closest(".tile");if(!t)return;
  e.preventDefault();
  P.drag={idx:t._idx,x:e.clientX,y:e.clientY,done:false};
  window.addEventListener("pointermove",onMove);window.addEventListener("pointerup",onUp,{once:true});
}
function onMove(e){
  var d=P&&P.drag;if(!d||d.done)return;
  var dx=e.clientX-d.x,dy=e.clientY-d.y;
  if(Math.hypot(dx,dy)<P.cell*0.4)return;
  var to;
  if(Math.abs(dx)>Math.abs(dy)){var c=d.idx%COLS+(dx>0?1:-1);if(c<0||c>=COLS)return;to=d.idx+(dx>0?1:-1)}
  else{to=d.idx+(dy>0?COLS:-COLS);if(to<0||to>=N)return}
  d.done=true;attempt(d.idx,to);
}
function onUp(){window.removeEventListener("pointermove",onMove);var d=P&&P.drag;if(d&&!d.done)tapSelect(d.idx);if(P)P.drag=null}
function markSel(idx,on){if(!P)return;var t=P.b.cells[idx],e=t&&P.els[t.id];if(e)e.classList.toggle("sel",on)}
function clearSel(){if(P&&P.sel!=null){markSel(P.sel,false);P.sel=null}}
function tapSelect(idx){
  if(!P||P.busy||P.ended)return;
  if(P.sel==null){P.sel=idx;markSel(idx,true);K.sound.tap()}
  else if(P.sel===idx)clearSel();
  else if(P.b.adjacent(P.sel,idx)){var a=P.sel;clearSel();attempt(a,idx)}
  else{clearSel();P.sel=idx;markSel(idx,true)}
}

/* ---------- hints ---------- */
function bestHint(){
  var mv=P.b.moves(),best=null,bs=-1;
  mv.forEach(function(m){
    var A=P.b.cells[m.a],B=P.b.cells[m.b],s;
    if(A.s||B.s)s=9;else{P.b.swapCells(m.a,m.b);s=Math.max(P.b.runAt(m.a),P.b.runAt(m.b));P.b.swapCells(m.a,m.b)}
    if(s>bs){bs=s;best=m}
  });
  return best;
}
function clearHint(){if(!P)return;var h=P.boardEl.querySelectorAll(".hint");for(var i=0;i<h.length;i++)h[i].classList.remove("hint")}
function showHint(){
  if(!P||P.busy||P.ended)return;
  var m=bestHint();if(!m)return;clearHint();
  [m.a,m.b].forEach(function(i){var e=P.els[P.b.cells[i].id];if(e)e.classList.add("hint")});
}
function scheduleHint(){if(!P)return;clearTimeout(P.hintT);P.hintT=setTimeout(showHint,P.i===0&&!P.used?2500:9000)}

/* ---------- a move ---------- */
async function attempt(a,b){
  if(!P||P.busy||P.ended||!P.b.adjacent(a,b))return false;
  P.busy=true;clearSel();clearHint();clearTimeout(P.hintT);
  var res=P.b.play(a,b);
  if(!res){await bounce(a,b);if(P){P.busy=false;scheduleHint()}return false}
  P.moves--;P.used++;hideTip();updateHud();K.sound.tap();K.bridge.haptic();
  await animate(res);
  if(!P)return true;
  P.busy=false;check();return true;
}
async function bounce(a,b){
  var ea=P.els[P.b.cells[a].id],eb=P.els[P.b.cells[b].id];K.sound.bad();
  var dx=((b%COLS)-(a%COLS))*P.cell*0.28,dy=(((b/COLS)|0)-((a/COLS)|0))*P.cell*0.28;
  var ta=ea.style.transform,tb=eb.style.transform;
  ea.style.transform=ta+" translate("+dx+"px,"+dy+"px)";eb.style.transform=tb+" translate("+(-dx)+"px,"+(-dy)+"px)";
  await K.wait(120);ea.style.transform=ta;eb.style.transform=tb;await K.wait(120);
}
async function animate(res){
  var A=P.els[res.aid],B=P.els[res.bid];
  pos(A,res.b,0);pos(B,res.a,0);
  await K.wait(170);
  for(var w=0;w<res.waves.length;w++){
    var wv=res.waves[w];if(!P)return;
    var cx=0,cy=0,n=0;
    wv.clear.forEach(function(id){
      var e=P.els[id];if(!e)return;
      if(P.L.goal.type==="collect"&&+e.dataset.t===P.L.goal.tile)P.collected++;
      cx+=e._idx%COLS;cy+=(e._idx/COLS)|0;n++;e.classList.add("pop");
    });
    if(n){K.sound.pop(wv.level);floatText("+"+wv.score,(cx/n+.5)*P.cell,(cy/n)*P.cell)}
    P.score+=wv.score;updateHud();
    await K.wait(190);
    if(!P)return;
    wv.clear.forEach(function(id){var e=P.els[id];if(e){e.remove();delete P.els[id]}});
    wv.morph.forEach(function(m){var e=P.els[m.id];if(e){e.dataset.s=m.s;e.classList.add("morph");(function(x){setTimeout(function(){x.classList.remove("morph")},320)})(e);e.setAttribute("aria-label",TILES[+e.dataset.t].icon+" special tile")}});
    wv.moved.forEach(function(m){pos(P.els[m.id],m.to,0)});
    wv.spawned.forEach(function(s){makeTile({id:s.id,t:s.t,s:0},s.idx,-s.drop*P.cell,true)});
    await K.wait(230);
  }
  if(res.shuffle&&P){K.toast("No moves left. Shuffling");res.shuffle.forEach(function(s){pos(P.els[s.id],s.to,0)});await K.wait(280)}
}
function floatText(t,x,y){var f=el("div","float",t);f.style.left=Math.max(4,x-18)+"px";f.style.top=y+"px";P.boardEl.appendChild(f);setTimeout(function(){if(f.parentNode)f.parentNode.removeChild(f)},900)}

/* ---------- ending a level ---------- */
function check(){
  if(!P)return;
  if(M3.goalMet(P.L.goal,P.score,P.collected))endLevel(true);
  else if(P.moves<=0)endLevel(false);
  else scheduleHint();
}
function endLevel(win){
  P.ended=true;clearTimeout(P.hintT);clearHint();
  var i=P.i;
  if(win){
    var frac=P.moves/P.total,stars=frac>=0.35?3:frac>=0.15?2:1;
    S.stars[i]=Math.max(S.stars[i]||0,stars);S.best[i]=Math.max(S.best[i]||0,P.score);
    S.unlocked=Math.max(S.unlocked,Math.min(LV.length,i+2));save();
    K.sound.win();K.bridge.track("level_win",{level:i+1,stars:stars,moves_left:P.moves});
    var last=i+1>=LV.length,btns=[];
    if(!last)btns.push({id:"next",label:"Next level",onClick:function(){startLevel(i+1)}});
    btns.push({id:"replay",label:"Play again",ghost:!last?true:false,onClick:function(){startLevel(i)}});
    btns.push({id:"levels",label:"All levels",ghost:true,onClick:showMap});
    K.modal({title:G.messages.win,stars:stars,text:last?"You cleared every level. Score "+P.score+".":"Score "+P.score+(P.moves?" · "+P.moves+" moves to spare":""),buttons:btns});
  }else{
    K.sound.lose();K.bridge.track("level_lose",{level:i+1});
    var btns2=[];
    if(S.bank>0)btns2.push({id:"bonus",label:"Use "+Math.min(5,S.bank)+" bonus moves ("+S.bank+" left)",keep:true,onClick:function(){var n=Math.min(5,S.bank);S.bank-=n;save();K.closeModal();more(n)}});
    if(AD)btns2.push({id:"ad",label:"Watch an ad for +5 moves",keep:true,onClick:function(){K.watchAd(function(){K.closeModal();more(5)},"moves")}});
    btns2.push({id:"retry",label:"Try again",ghost:btns2.length>0,onClick:function(){startLevel(i)}});
    btns2.push({id:"levels",label:"All levels",ghost:true,onClick:showMap});
    K.modal({title:G.messages.lose,text:"Out of moves. Score "+P.score+" of "+(P.L.goal.type==="score"?P.L.goal.target:P.L.goal.count+" to collect")+".",buttons:btns2});
  }
}
function more(n){if(!P)return;P.ended=false;P.moves+=n;updateHud();scheduleHint()}

/* ---------- QA hooks ---------- */
K.hooks({
  spec:SPEC,get S(){return S},get P(){return P},
  startLevel:startLevel,showMap:showMap,move:attempt,bestMove:function(){return P?bestHint():null},
  setMoves:function(n){P.moves=n;updateHud()},setGoal:function(g){P.L.goal=g;updateHud()},
  domCheck:function(){
    var bad=[];if(!P)return["no level"];
    var tiles=P.boardEl.querySelectorAll(".tile");
    if(tiles.length!==N)bad.push("DOM has "+tiles.length+" tiles, expected "+N);
    P.b.cells.forEach(function(t,idx){var e=P.els[t.id];if(!e)bad.push("tile "+t.id+" missing in DOM");else if(e._idx!==idx)bad.push("tile "+t.id+" drawn at "+e._idx+" but belongs at "+idx);else if(e.dataset.s!==String(t.s))bad.push("tile "+t.id+" special mismatch")});
    return bad;
  }
});
showMap();
K.bridge.track("open",{});
})();
