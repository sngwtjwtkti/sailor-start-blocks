/* Sailor quiz runtime v1.0 */
(function(){
"use strict";
var K=window.Kit,SPEC=K.SPEC,G=SPEC.game,el=K.el;
var app=document.getElementById("app");K.mount(app);
var store=K.store("sailor:"+SPEC.id);
function fresh(){return {v:1,best:0,played:0,correct:0,lifelines:3,recent:[],sound:true}}
var S=Object.assign(fresh(),store.get()||{});K.setSound(S.sound);
function save(){store.set(S)}
var Q=G.questions,SECS=G.secondsPerQuestion,N=G.roundSize,LET=["A","B","C","D"];
var IAP=SPEC.monetization.iap||[],AD=!!(SPEC.monetization.rewardedAd&&SPEC.monetization.rewardedAd.enabled);
var screen=null,P=null;
function mountScreen(sc){if(screen&&screen.parentNode)screen.parentNode.removeChild(screen);screen=sc;app.appendChild(sc)}
function rankFor(pct){var r=G.ranks[0];G.ranks.forEach(function(x){if(pct>=x.min)r=x});return r}
function topBar(title,back){
  var top=el("div","top");
  if(back){var b=el("button","iconbtn");b.setAttribute("aria-label","Quit round");b.innerHTML=K.ui("back");b.addEventListener("click",back);top.appendChild(b)}
  var h=el("h1","title",title);h.setAttribute("data-fit","");top.appendChild(h);
  if(!back&&IAP.length){var sb=el("button","iconbtn");sb.setAttribute("aria-label","Store");sb.innerHTML=K.ui("store");sb.addEventListener("click",function(){K.storeModal(IAP,function(it){S.lifelines+=it.grant.amount;save();K.bridge.track("iap_grant",{id:it.id})})});top.appendChild(sb)}
  var gear=el("button","iconbtn");gear.setAttribute("aria-label","Settings");gear.innerHTML=K.ui("gear");
  gear.addEventListener("click",function(){K.settings({onSound:function(v){S.sound=v;save()},onReset:function(){store.del();S=fresh();K.setSound(true);showHome()}})});
  top.appendChild(gear);return top;
}

/* ---------- home ---------- */
function showHome(){
  P=null;var sc=el("div","screen home");
  sc.appendChild(topBar(SPEC.title));
  var body=el("div","qhome");
  var hero=el("div","qhero");hero.innerHTML=K.svg(SPEC.theme.hero);body.appendChild(hero);
  var t=el("p","qtopic",G.topic);t.setAttribute("data-fit","");body.appendChild(t);
  var stats=el("div","qstats");
  var bp=S.played?rankFor(S.best/(N*150)*100).title:"";
  stats.innerHTML='<div><b>'+S.best+'</b><span>Best score</span></div><div><b>'+S.played+'</b><span>Rounds played</span></div>';
  body.appendChild(stats);
  var play=el("button","btn big");play.dataset.id="play";play.textContent="Play";play.addEventListener("click",startRound);body.appendChild(play);
  body.appendChild(el("p","qnote",N+" questions · "+SECS+" seconds each"));
  sc.appendChild(body);mountScreen(sc);
}

/* ---------- a round ---------- */
function pick(){
  var rng=K.rng(K.seed()),all=Q.map(function(q,i){return i}),unseen=all.filter(function(i){return S.recent.indexOf(i)<0});
  var pool=K.shuffle(unseen,rng);
  if(pool.length<N)pool=pool.concat(K.shuffle(all.filter(function(i){return pool.indexOf(i)<0}),rng));
  var ids=pool.slice(0,N),keep=Math.max(0,Q.length-N);
  S.recent=keep?S.recent.concat(ids).slice(-keep):[];save();return ids;
}
function startRound(){
  P={ids:pick(),i:0,score:0,correct:0,streak:0,left:SECS,answered:false,over:false,qi:0,order:[0,1,2,3],hidden:{}};
  K.bridge.track("round_start",{});buildPlay();showQuestion(P.ids[0]);
}
function buildPlay(){
  var sc=el("div","screen play");
  sc.appendChild(topBar(SPEC.title,function(){
    if(!P||P.over)return showHome();
    K.modal({title:"Leave this round?",text:"Your score for this round won't be saved.",buttons:[{label:"Keep playing"},{id:"leave",label:"Leave",ghost:true,onClick:showHome}]});
  }));
  var hdr=el("div","qhead");
  hdr.innerHTML='<div class="qprog"><b class="pn">1</b><span> / '+N+'</span></div><div class="qpills"><span class="qs"><b class="sn">0</b> pts</span><span class="qstreak" hidden></span></div>';
  sc.appendChild(hdr);
  var tm=el("div","bar qtimer");tm.innerHTML="<i></i>";sc.appendChild(tm);
  var card=el("div","qcard");var qt=el("p","qtext");qt.setAttribute("data-fit","");card.appendChild(qt);sc.appendChild(card);
  var opts=el("div","opts");opts.setAttribute("role","group");opts.setAttribute("aria-label","Answers");sc.appendChild(opts);
  var foot=el("div","qfoot");sc.appendChild(foot);
  mountScreen(sc);
  P.ui={pn:hdr.querySelector(".pn"),sn:hdr.querySelector(".sn"),streak:hdr.querySelector(".qstreak"),bar:tm.querySelector("i"),qt:qt,opts:opts,foot:foot,title:sc.querySelector(".title")};
}
function updateHead(){
  P.ui.pn.textContent=Math.min(P.i+1,N);P.ui.sn.textContent=P.score;
  if(P.streak>=2){P.ui.streak.hidden=false;P.ui.streak.innerHTML=K.svg("fire")+"<b>"+P.streak+"</b>"}else P.ui.streak.hidden=true;
}
function showQuestion(qi){
  var q=Q[qi];P.qi=qi;P.answered=false;P.left=SECS;P.hidden={};
  P.order=K.shuffle([0,1,2,3],K.rng(K.seed()));
  P.ui.qt.textContent=q.q;P.ui.title.textContent=SPEC.title;
  P.ui.opts.innerHTML="";
  P.order.forEach(function(orig,pos){
    var b=el("button","opt");b.dataset.pos=pos;b.dataset.orig=orig;
    b.setAttribute("aria-label",LET[pos]+": "+q.options[orig]);
    b.innerHTML='<span class="ol">'+LET[pos]+'</span><span class="ot"></span>';
    b.querySelector(".ot").textContent=q.options[orig];
    b.addEventListener("click",function(){answer(pos)});
    P.ui.opts.appendChild(b);
  });
  P.ui.foot.innerHTML="";
  var ll=el("button","chip");ll.dataset.id="fifty";ll.addEventListener("click",fifty);P.ui.foot.appendChild(ll);P.ui.ll=ll;
  P.ui.timerText=el("span","qsecs");P.ui.foot.appendChild(P.ui.timerText);
  lifelineLabel();updateHead();tickUI();
}
function lifelineLabel(){
  var ll=P.ui.ll;
  if(S.lifelines>0){ll.textContent="50/50 · "+S.lifelines+" left";ll.disabled=P.answered}
  else if(AD){ll.textContent="Watch an ad for a 50/50";ll.disabled=P.answered}
  else{ll.textContent="50/50 · none left";ll.disabled=true}
}
function fifty(){
  if(P.answered||P.over)return;
  var useIt=function(){
    var q=Q[P.qi],wrong=[];P.order.forEach(function(orig,pos){if(orig!==q.answer&&!P.hidden[pos])wrong.push(pos)});
    if(wrong.length<2)return;
    K.shuffle(wrong,K.rng(K.seed())).slice(0,2).forEach(function(pos){P.hidden[pos]=1;var b=P.ui.opts.querySelector('[data-pos="'+pos+'"]');b.disabled=true;b.classList.add("gone")});
    K.sound.tap();K.bridge.track("lifeline",{});
  };
  if(S.lifelines>0){S.lifelines--;save();useIt();lifelineLabel()}
  else if(AD)K.watchAd(function(){useIt();lifelineLabel()},"lifeline");
}
function tickUI(){P.ui.bar.style.width=Math.max(0,P.left/SECS*100)+"%";if(P.ui.timerText)P.ui.timerText.textContent=Math.ceil(Math.max(0,P.left))+"s"}
function tick(dt){
  if(!P||P.over||P.answered||K.modalOpen())return;
  P.left-=dt;tickUI();
  if(P.left<=0)answer(-1);
}
function answer(pos){
  if(!P||P.answered||P.over)return;
  P.answered=true;
  var q=Q[P.qi],correctPos=P.order.indexOf(q.answer),right=pos===correctPos;
  var btns=P.ui.opts.querySelectorAll(".opt");
  for(var i=0;i<btns.length;i++){btns[i].disabled=true;if(+btns[i].dataset.pos===correctPos)btns[i].classList.add("right");else if(+btns[i].dataset.pos===pos)btns[i].classList.add("wrong")}
  var gain=0;
  if(right){P.streak++;P.correct++;gain=100+Math.ceil(P.left/SECS*50)+Math.min(P.streak-1,5)*10;P.score+=gain;K.sound.good();K.bridge.haptic()}
  else{P.streak=0;K.sound.bad()}
  K.bridge.track("answer",{right:right});
  updateHead();lifelineLabel();
  var foot=P.ui.foot;foot.innerHTML="";
  var fp=el("div","qfact"+(right?" ok":" no"));
  var head=el("b",null,pos===-1?"Time's up":right?"Correct +"+gain:"Not quite");fp.appendChild(head);
  fp.appendChild(el("span",null,right?(q.fact||""):"The answer is "+q.options[q.answer]+(q.fact?". "+q.fact:".")));
  foot.appendChild(fp);
  var last=P.i+1>=N,nx=el("button","btn");nx.dataset.id="next";nx.textContent=last?"See results":"Next";nx.addEventListener("click",next);foot.appendChild(nx);
}
function next(){
  if(P.i+1>=N)return finish();
  P.i++;showQuestion(P.ids[P.i]);
}

/* ---------- results ---------- */
function finish(){
  P.over=true;
  var pct=Math.round(P.correct/N*100),rank=rankFor(pct),isBest=P.score>S.best;
  S.played++;S.correct+=P.correct;if(isBest)S.best=P.score;save();
  K.sound.win();K.bridge.track("round_end",{score:P.score,correct:P.correct});
  var sc=el("div","screen results");
  sc.appendChild(topBar(SPEC.title));
  var b=el("div","qres");
  b.innerHTML='<div class="qhero">'+K.svg(SPEC.theme.hero)+'</div><h2 class="rank" data-fit></h2><p class="rsub"></p><div class="rscore"></div>';
  b.querySelector(".rank").textContent=rank.title;
  b.querySelector(".rsub").textContent=P.correct+" of "+N+" correct";
  b.querySelector(".rscore").innerHTML="<b>"+P.score+"</b><span>points"+(isBest&&P.score>0?" · new best":"")+"</span>";
  var acts=el("div","racts");
  var again=el("button","btn big");again.dataset.id="again";again.textContent="Play again";again.addEventListener("click",startRound);acts.appendChild(again);
  if(navigator.share){var sh=el("button","btn ghost");sh.dataset.id="share";sh.innerHTML=K.ui("share")+"<span>Share</span>";sh.addEventListener("click",function(){K.share("I scored "+P.score+" in "+SPEC.title+": "+rank.title+"!")});acts.appendChild(sh)}
  var home=el("button","btn ghost");home.dataset.id="home";home.textContent="Home";home.addEventListener("click",showHome);acts.appendChild(home);
  b.appendChild(acts);sc.appendChild(b);mountScreen(sc);
}

K.loop(tick);
K.hooks({
  spec:SPEC,get S(){return S},get P(){return P},play:startRound,tick:function(sec){var left=sec;while(left>0){var d=Math.min(0.25,left);tick(d);left-=d}},
  current:function(){if(!P)return null;var q=Q[P.qi];return {qi:P.qi,correctPos:P.order.indexOf(q.answer),answered:P.answered}},
  render:function(qi){if(!P||P.over)startRound();showQuestion(qi)},answer:answer,next:next
});
showHome();K.bridge.track("open",{});
})();
