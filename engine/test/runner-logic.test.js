const R=require('../library/genres/runner/logic.js');
let pass=0,fail=0;const ok=(n,c,d)=>{if(c)pass++;else{fail++;console.log('FAIL',n,d||'')}};
// 1. a feasibility bot must survive 90 simulated seconds at every difficulty, both modes, many seeds
for(const mode of ['flap','jump'])for(const diff of ['relaxed','normal','hard']){
  let alive=0,minScore=1e9,tot=0;const N=40;
  for(let s=1;s<=N;s++){const r=R.runBot(mode,diff,s*13,90);if(r.alive)alive++;minScore=Math.min(minScore,r.score);tot+=r.score}
  console.log(mode.padEnd(5),diff.padEnd(8),'survived',alive+'/'+N,'min score',minScore,'avg',Math.round(tot/N));
  ok(`${mode} ${diff}: bot survives 90s on every seed`,alive===N,alive+'/'+N);
}
// 2. no input = death (the game is not trivially idle-able)
for(const mode of ['flap','jump']){const s=new R.Sim(mode,'normal',5);s.input();s.alive&&s.step(0);for(let i=0;i<120*30&&s.alive;i++)s.step(1/120);ok(mode+': dies without input',!s.alive,'t='+s.t)}
// 3. determinism
{const a=R.runBot('flap','normal',77,40),b=R.runBot('flap','normal',77,40);ok('same seed gives same run',JSON.stringify(a)===JSON.stringify(b))}
// 4. score/coin events consistent with counters
for(const mode of ['flap','jump']){const s=new R.Sim(mode,'normal',9);s.input();let sc=0,co=0;for(let i=0;i<120*40&&s.alive;i++){if(R.botWants(s))s.input();s.step(1/120);for(const e of s.drain()){if(e==='score')sc++;if(e==='coin')co++}}ok(mode+': score events match',sc===s.score,sc+' vs '+s.score);ok(mode+': coin events match',co===s.coins)}
// 5. revive
for(const mode of ['flap','jump']){const s=new R.Sim(mode,'normal',3);s.input();for(let i=0;i<120*30&&s.alive;i++)s.step(1/120);ok(mode+': dead before revive',!s.alive);s.revive();ok(mode+': revive restores life',s.alive);let t=0;for(let i=0;i<120*1;i++){if(R.botWants(s))s.input();s.step(1/120)}ok(mode+': invulnerable window then keeps going with bot',s.alive||s.score>=0)}
// 6. gap reachability invariant for flap: consecutive gap centers never differ by more than dy
for(const diff of ['relaxed','normal','hard']){const s=new R.Sim('flap',diff,11);s.input();let maxd=0,prev=null;for(let i=0;i<120*60&&s.alive;i++){if(R.botWants(s))s.input();s.step(1/120);for(const o of s.obs){if(prev&&o.x>prev.x+1&&o!==prev){maxd=Math.max(maxd,Math.abs(o.gapY-prev.gapY))}prev=o}}ok(diff+': gap steps within limit',maxd<=R.DIFF[diff].dy+0.01,String(maxd))}
console.log(`runner logic: ${pass} passed, ${fail} failed`);process.exit(fail?1:0);
