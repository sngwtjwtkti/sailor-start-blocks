/* Sailor runner logic v1.0: fixed-step deterministic physics, runs in the browser and in Node */
(function(root){
"use strict";
var W=360,H=640,GT=548; // world size and ground top
var DIFF={
  relaxed:{speed:118,gap:208,dy:120,spacing:236,jspeed:215,ramp:.9},
  normal:{speed:146,gap:184,dy:140,spacing:236,jspeed:250,ramp:1.1},
  hard:{speed:176,gap:162,dy:150,spacing:232,jspeed:285,ramp:1.3}
};
var FLAP={g:1500,vflap:-415,maxFall:640,x:96,r:17,pw:64};
var JUMP={g:2300,v:780,x:92,hw:14,hh:30};
function mulberry32(a){return function(){a|=0;a=a+0x6D2B79F5|0;var t=Math.imul(a^a>>>15,1|a);t=t+Math.imul(t^t>>>7,61|t)^t;return((t^t>>>14)>>>0)/4294967296}}

function Sim(mode,difficulty,seed){this.mode=mode;this.d=DIFF[difficulty]||DIFF.normal;this.seed=seed;this.reset()}
Sim.W=W;Sim.H=H;Sim.GT=GT;Sim.FLAP=FLAP;Sim.JUMP=JUMP;Sim.DIFF=DIFF;
Sim.prototype.reset=function(){
  this.rng=mulberry32(this.seed);this.t=0;this.alive=true;this.started=false;this.score=0;this.coins=0;this.inv=0;
  this.scroll=0;this.obs=[];this.events=[];
  if(this.mode==="flap"){this.y=H*0.42;this.vy=0;this.lastGap=H*0.4;this.nextX=W+140}
  else{this.h=0;this.vh=0;this.nextX=W+160}
  this.fill();
};
Sim.prototype.speed=function(){
  var cap=Math.min(this.score,45),b=this.mode==="flap"?this.d.speed:this.d.jspeed;
  return b+this.d.ramp*cap*(this.mode==="flap"?0.8:1.1);
};
Sim.prototype.fill=function(){
  while(this.nextX<W+420){
    if(this.mode==="flap"){
      var gap=this.d.gap,margin=gap/2+46,lo=margin,hi=GT-margin;
      var gy=Math.max(lo,Math.min(hi,this.lastGap+(this.rng()*2-1)*this.d.dy));
      this.lastGap=gy;
      this.obs.push({x:this.nextX,gapY:gy,gap:gap,w:FLAP.pw,passed:false,coin:this.rng()<0.65,taken:false});
      this.nextX+=Math.max(this.d.spacing,this.speed()*1.55);
    }else{
      var s=this.speed(),w=26+((this.rng()*3)|0)*10,hgt=34+((this.rng()*4)|0)*10,wide=this.rng()<0.25?2:1;
      w=w*wide;
      // an obstacle must always be clearable: the airborne window above its top must outlast crossing its width
      var disc=JUMP.v*JUMP.v-2*JUMP.g*(hgt+3),win=disc>0?2*Math.sqrt(disc)/JUMP.g:0.2;
      w=Math.max(24,Math.min(w,s*win*0.8-2*JUMP.hw));
      this.obs.push({x:this.nextX,w:w,hgt:hgt,passed:false,coin:this.rng()<0.6,taken:false});
      var minGap=s*0.58+74;
      this.nextX+=w+minGap+this.rng()*150;
    }
  }
};
Sim.prototype.input=function(){
  if(!this.alive)return;
  this.started=true;
  if(this.mode==="flap"){this.vy=FLAP.vflap;this.events.push("flap")}
  else if(this.h<=0.01){this.vh=JUMP.v;this.h=0.02;this.events.push("flap")}
};
Sim.prototype.die=function(){if(this.inv>0)return;this.alive=false;this.events.push("die")};
Sim.prototype.step=function(dt){
  if(!this.alive||!this.started)return;
  this.t+=dt;if(this.inv>0)this.inv-=dt;
  var sp=this.speed(),dx=sp*dt,i,o;
  this.scroll+=dx;
  for(i=0;i<this.obs.length;i++)this.obs[i].x-=dx;
  this.nextX-=dx;
  if(this.mode==="flap"){
    var F=FLAP;
    this.vy=Math.min(this.vy+F.g*dt,F.maxFall);this.y+=this.vy*dt;
    if(this.y<F.r){this.y=F.r;if(this.vy<0)this.vy=0}
    if(this.y+F.r>=GT){this.y=GT-F.r;this.die()}
    for(i=0;i<this.obs.length;i++){
      o=this.obs[i];
      var hit=F.x+F.r*0.85>o.x&&F.x-F.r*0.85<o.x+o.w;
      if(hit&&(this.y-F.r*0.85<o.gapY-o.gap/2||this.y+F.r*0.85>o.gapY+o.gap/2))this.die();
      if(!o.passed&&o.x+o.w/2<F.x){o.passed=true;this.score++;this.events.push("score")}
      if(o.coin&&!o.taken&&Math.abs(o.x+o.w/2-F.x)<F.r+12&&Math.abs(o.gapY-this.y)<F.r+14){o.taken=true;this.coins++;this.events.push("coin")}
    }
  }else{
    var J=JUMP;
    if(this.h>0||this.vh>0){this.vh-=J.g*dt;this.h+=this.vh*dt;if(this.h<=0){this.h=0;this.vh=0}}
    for(i=0;i<this.obs.length;i++){
      o=this.obs[i];
      if(J.x+J.hw>o.x&&J.x-J.hw<o.x+o.w&&this.h<o.hgt-3)this.die();
      if(!o.passed&&o.x+o.w<J.x-J.hw){o.passed=true;this.score++;this.events.push("score")}
      var cx=o.x+o.w/2,cy=o.hgt+58;
      if(o.coin&&!o.taken&&Math.abs(cx-J.x)<J.hw+16&&Math.abs((this.h+J.hh/2)-cy)<J.hh/2+16){o.taken=true;this.coins++;this.events.push("coin")}
    }
  }
  while(this.obs.length&&this.obs[0].x+this.obs[0].w<-30)this.obs.shift();
  this.fill();
};
Sim.prototype.revive=function(){
  this.alive=true;this.inv=1.4;this.events.push("revive");
  var self=this;
  this.obs=this.obs.filter(function(o){return o.x>(self.mode==="flap"?FLAP.x+FLAP.pw+40:JUMP.x+90)});
  if(this.mode==="flap"){this.y=Math.max(FLAP.r+10,Math.min(GT-80,this.obs.length?this.obs[0].gapY:H*0.4));this.vy=-120}
  else{this.h=0;this.vh=0}
  this.nextX=Math.max(this.nextX,this.obs.length?this.obs[this.obs.length-1].x+this.obs[this.obs.length-1].w+300:W+160);
  this.fill();
};
Sim.prototype.drain=function(){var e=this.events;this.events=[];return e};
Sim.prototype.nextObs=function(){
  var x=this.mode==="flap"?FLAP.x:JUMP.x;
  for(var i=0;i<this.obs.length;i++){var o=this.obs[i];if(this.mode==="flap"?(o.x+o.w>x-FLAP.r):(o.x+o.w>x-JUMP.hw))return o}
  return null;
};

var BOT_OFF=0.37;
/* test bots: flap uses a one-step lookahead on gravity; jump solves the parabola exactly */
function botWants(sim){
  if(!sim.alive)return false;
  var o=sim.nextObs();
  if(sim.mode==="flap"){
    var F=FLAP,target=o?o.gapY+o.gap*BOT_OFF:Sim.H*0.5,tau=0.09;
    var yp=sim.y+sim.vy*tau+0.5*F.g*tau*tau;
    return yp>target;
  }
  if(!o||sim.h>0.01)return false;
  var J=JUMP,sp=sim.speed(),disc=J.v*J.v-2*J.g*(o.hgt+3);
  if(disc<0)return false;
  var r=Math.sqrt(disc),t1=(J.v-r)/J.g,t2=(J.v+r)/J.g,tm=(t1+t2)/2;
  var gapPx=o.x-(J.x+J.hw),trigger=sp*tm-J.hw-o.w/2;
  return gapPx<=trigger&&gapPx>-o.w;
}
function runBot(mode,difficulty,seed,seconds){
  var s=new Sim(mode,difficulty,seed),dt=1/120,steps=Math.round(seconds/dt);s.input();
  for(var i=0;i<steps&&s.alive;i++){if(botWants(s))s.input();s.step(dt)}
  return {alive:s.alive,score:s.score,coins:s.coins,t:s.t};
}
root.RUN={setBotOffset:function(v){BOT_OFF=v},Sim:Sim,botWants:botWants,runBot:runBot,W:W,H:H,GT:GT,DIFF:DIFF};
if(typeof module!=="undefined"&&module.exports)module.exports=root.RUN;
})(typeof window!=="undefined"?window:globalThis);
