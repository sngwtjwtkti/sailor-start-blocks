/* Sailor match-3 logic v1.0: pure rules, runs in the browser and in Node */
(function(root){
"use strict";
var SP={NONE:0,ROW:1,COL:2,BOMB:3};
function mulberry32(a){return function(){a|=0;a=a+0x6D2B79F5|0;var t=Math.imul(a^a>>>15,1|a);t=t+Math.imul(t^t>>>7,61|t)^t;return((t^t>>>14)>>>0)/4294967296}}

function Board(cols,rows,types,rng){this.cols=cols;this.rows=rows;this.types=types;this.rng=rng||mulberry32(1);this.cells=new Array(cols*rows);this.nextId=1}
Board.from=function(cols,rows,types,arr,rng){var b=new Board(cols,rows,types,rng);for(var i=0;i<arr.length;i++){var v=arr[i];b.cells[i]=b.tile(typeof v==="object"?v.t:v,typeof v==="object"?(v.s||0):0)}return b};
Board.prototype.tile=function(t,s){return {id:this.nextId++,t:t,s:s||0}};
Board.prototype.adjacent=function(a,b){var C=this.cols,dc=Math.abs(a%C-b%C),dr=Math.abs(((a/C)|0)-((b/C)|0));return dc+dr===1};
// give every cell a random type without creating any run of three
Board.prototype.assign=function(){
  var C=this.cols,i,t;
  for(i=0;i<this.cells.length;i++){
    var c=i%C,r=(i/C)|0,bad={};
    if(c>=2&&this.cells[i-1].t===this.cells[i-2].t)bad[this.cells[i-1].t]=1;
    if(r>=2&&this.cells[i-C].t===this.cells[i-2*C].t)bad[this.cells[i-C].t]=1;
    var opts=[];for(t=0;t<this.types;t++)if(!bad[t])opts.push(t);
    this.cells[i].t=opts[(this.rng()*opts.length)|0];
  }
};
Board.prototype.fill=function(){
  for(var i=0;i<this.cells.length;i++)this.cells[i]=this.tile(0);
  this.assign();var g=0;
  while(!this.moves().length&&g++<200)this.assign();
};
Board.prototype.swapCells=function(a,b){var t=this.cells[a];this.cells[a]=this.cells[b];this.cells[b]=t};
// longest straight run through a cell
Board.prototype.runAt=function(i){
  var C=this.cols,R=this.rows,t=this.cells[i].t,c=i%C,r=(i/C)|0,h=1,v=1,x;
  for(x=c-1;x>=0&&this.cells[r*C+x].t===t;x--)h++;
  for(x=c+1;x<C&&this.cells[r*C+x].t===t;x++)h++;
  for(x=r-1;x>=0&&this.cells[x*C+c].t===t;x--)v++;
  for(x=r+1;x<R&&this.cells[x*C+c].t===t;x++)v++;
  return Math.max(h,v);
};
Board.prototype.isValidSwap=function(a,b){
  if(!this.cells[a]||!this.cells[b]||!this.adjacent(a,b))return false;
  if(this.cells[a].s||this.cells[b].s)return true;
  this.swapCells(a,b);var ok=this.runAt(a)>=3||this.runAt(b)>=3;this.swapCells(a,b);return ok;
};
Board.prototype.moves=function(){
  var out=[],C=this.cols,R=this.rows,r,c,i;
  for(r=0;r<R;r++)for(c=0;c<C;c++){
    i=r*C+c;
    if(c+1<C&&this.isValidSwap(i,i+1))out.push({a:i,b:i+1});
    if(r+1<R&&this.isValidSwap(i,i+C))out.push({a:i,b:i+C});
  }
  return out;
};
Board.prototype.findRuns=function(){
  var runs=[],C=this.cols,R=this.rows,cells=this.cells,r,c,k,x,idx;
  for(r=0;r<R;r++){c=0;while(c<C){
    var t=cells[r*C+c]?cells[r*C+c].t:-1;k=c+1;
    while(k<C&&cells[r*C+k]&&cells[r*C+k].t===t)k++;
    if(t>=0&&k-c>=3){idx=[];for(x=c;x<k;x++)idx.push(r*C+x);runs.push({idx:idx,dir:"h",t:t})}
    c=k;
  }}
  for(c=0;c<C;c++){r=0;while(r<R){
    var u=cells[r*C+c]?cells[r*C+c].t:-1;k=r+1;
    while(k<R&&cells[k*C+c]&&cells[k*C+c].t===u)k++;
    if(u>=0&&k-r>=3){idx=[];for(x=r;x<k;x++)idx.push(x*C+c);runs.push({idx:idx,dir:"v",t:u})}
    r=k;
  }}
  return runs;
};
Board.prototype.reshuffle=function(){
  var tiles=this.cells.slice(),tries=0,ok=false,i,j,x;
  while(tries++<300){
    for(i=tiles.length-1;i>0;i--){j=(this.rng()*(i+1))|0;x=tiles[i];tiles[i]=tiles[j];tiles[j]=x}
    for(i=0;i<tiles.length;i++)this.cells[i]=tiles[i];
    if(!this.findRuns().length&&this.moves().length){ok=true;break}
  }
  if(!ok){var g=0;do{this.assign()}while(!this.moves().length&&g++<200)}
};

// Play a swap. Returns null if illegal, otherwise a full timeline for animation.
Board.prototype.play=function(a,b){
  if(!this.isValidSwap(a,b))return null;
  var C=this.cols,R=this.rows,N=C*R,self=this,i,c,r;
  var A0=this.cells[a],B0=this.cells[b];
  this.swapCells(a,b); // B0 now sits at a, A0 at b
  var forced={},forcedColor={},allBoard=A0.s===SP.BOMB&&B0.s===SP.BOMB;
  if(A0.s){forced[b]=1;if(A0.s===SP.BOMB)forcedColor[b]=B0.t}
  if(B0.s){forced[a]=1;if(B0.s===SP.BOMB)forcedColor[a]=A0.t}
  var waves=[],total=0,cleared={},wi=0,first=true;
  for(;;){
    var runs=this.findRuns(),clear={};
    var hasForced=first&&(allBoard||Object.keys(forced).length>0);
    if(!runs.length&&!hasForced)break;
    runs.forEach(function(run){run.idx.forEach(function(k){clear[k]=1})});
    if(first){if(allBoard)for(i=0;i<N;i++)clear[i]=1;Object.keys(forced).forEach(function(k){clear[k]=1})}
    var spawns=[];
    runs.forEach(function(run){
      if(run.idx.length<4)return;
      var pos=run.idx[(run.idx.length/2)|0];
      if(first){if(run.idx.indexOf(b)>-1)pos=b;else if(run.idx.indexOf(a)>-1)pos=a}
      spawns.push({idx:pos,s:run.idx.length>=5?SP.BOMB:(run.dir==="h"?SP.COL:SP.ROW)});
    });
    // chain reactions: specials inside the cleared set fire their effect
    var queue=Object.keys(clear).map(Number),done={},bonus=0;
    while(queue.length){
      var q=queue.pop(),tl=this.cells[q];
      if(!tl||!tl.s||done[q])continue;
      done[q]=1;bonus+=50;
      var add=[];
      if(tl.s===SP.ROW){r=(q/C)|0;for(c=0;c<C;c++)add.push(r*C+c)}
      else if(tl.s===SP.COL){c=q%C;for(r=0;r<R;r++)add.push(r*C+c)}
      else{var col=(first&&forcedColor[q]!==undefined)?forcedColor[q]:tl.t;for(i=0;i<N;i++)if(this.cells[i]&&this.cells[i].t===col)add.push(i)}
      add.forEach(function(j){if(!clear[j]){clear[j]=1;queue.push(j)}});
    }
    // the tile that becomes a special survives
    var morph=[],kept={};
    spawns.forEach(function(sp){
      var tl=self.cells[sp.idx];
      if(!tl||tl.s||kept[sp.idx])return;
      kept[sp.idx]=1;delete clear[sp.idx];tl.s=sp.s;morph.push({id:tl.id,s:sp.s});
    });
    var ids=[],count=0;
    Object.keys(clear).forEach(function(k){
      var tl=self.cells[k];if(!tl)return;
      ids.push(tl.id);cleared[tl.t]=(cleared[tl.t]||0)+1;count++;self.cells[k]=null;
    });
    var ws=count*10*(wi+1)+bonus;total+=ws;
    var moved=[],spawned=[];
    for(c=0;c<C;c++){
      var write=R-1;
      for(r=R-1;r>=0;r--){
        var from=r*C+c;
        if(this.cells[from]){
          if(write!==r){this.cells[write*C+c]=this.cells[from];this.cells[from]=null;moved.push({id:this.cells[write*C+c].id,to:write*C+c})}
          write--;
        }
      }
      for(r=write;r>=0;r--){
        var nt=this.tile((this.rng()*this.types)|0);
        this.cells[r*C+c]=nt;spawned.push({id:nt.id,t:nt.t,idx:r*C+c,drop:write+1});
      }
    }
    waves.push({clear:ids,morph:morph,moved:moved,spawned:spawned,score:ws,count:count,level:wi+1,
      center:ids.length?null:null});
    wi++;first=false;
    if(wi>40)break;
  }
  var shuffle=null;
  if(!this.moves().length){this.reshuffle();shuffle=this.cells.map(function(t,k){return {id:t.id,to:k}})}
  return {a:a,b:b,aid:A0.id,bid:B0.id,waves:waves,score:total,cleared:cleared,shuffle:shuffle};
};

/* ---------- bot used for balance simulation and tests ---------- */
function goalMet(g,score,collected){return g.type==="score"?score>=g.target:collected>=g.count}
function pickMove(b,goal,rng){
  var mv=b.moves(),best=null,bs=-1,k;
  for(k=0;k<mv.length;k++){
    var m=mv[k],A=b.cells[m.a],B=b.cells[m.b],s;
    if(A.s||B.s)s=6;
    else{b.swapCells(m.a,m.b);s=Math.max(b.runAt(m.a),b.runAt(m.b));
      if(goal.type==="collect"&&(b.cells[m.a].t===goal.tile||b.cells[m.b].t===goal.tile))s+=1.5;
      b.swapCells(m.a,m.b)}
    s+=rng()*0.4;
    if(s>bs){bs=s;best=m}
  }
  return best;
}
function simulateLevel(L,cols,rows,types,seed){
  var rng=mulberry32(seed),b=new Board(cols,rows,types,rng);b.fill();
  var moves=L.moves,score=0,collected=0;
  while(moves>0){
    var m=pickMove(b,L.goal,rng);if(!m)break;
    var r=b.play(m.a,m.b);if(!r)break;
    moves--;score+=r.score;if(L.goal.type==="collect")collected+=r.cleared[L.goal.tile]||0;
    if(goalMet(L.goal,score,collected))return {won:true,left:moves,score:score};
  }
  return {won:false,left:0,score:score};
}
function winRate(L,cols,rows,types,n,seed0){var w=0;for(var s=0;s<n;s++)if(simulateLevel(L,cols,rows,types,(seed0||1000)+s).won)w++;return w/n}

root.M3={SP:SP,Board:Board,mulberry32:mulberry32,pickMove:pickMove,goalMet:goalMet,simulateLevel:simulateLevel,winRate:winRate};
if(typeof module!=="undefined"&&module.exports)module.exports=root.M3;
})(typeof window!=="undefined"?window:globalThis);
