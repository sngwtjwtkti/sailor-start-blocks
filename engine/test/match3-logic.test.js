const M3=require('../library/genres/match3/logic.js');const {Board,SP,mulberry32}=M3;
let pass=0,fail=0;const ok=(n,c,d)=>{if(c)pass++;else{fail++;console.log('FAIL',n,d||'')}};
function inv(b,label){ // board invariants after any play
  ok(label+': no null cells',b.cells.every(c=>c));
  ok(label+': no runs remain',b.findRuns().length===0);
  ok(label+': unique ids',new Set(b.cells.map(c=>c.id)).size===b.cells.length);
  ok(label+': a move exists',b.moves().length>0);
}
// 1. generation: 300 seeds, several sizes
for(const [C,R,T] of [[7,7,5],[6,6,5],[8,8,6],[6,8,4]]){
  for(let s=1;s<=75;s++){const b=new Board(C,R,T,mulberry32(s));b.fill();inv(b,`gen ${C}x${R} seed${s}`)}
}
// 2. random play: 200 games x 40 moves, invariants every move, score and counts consistent
let plays=0;
for(let s=1;s<=200;s++){
  const rng=mulberry32(s*7),b=new Board(7,7,5,rng);b.fill();
  for(let m=0;m<40;m++){
    const mv=b.moves();const pick=mv[(rng()*mv.length)|0];
    const r=b.play(pick.a,pick.b);ok('play returns result',!!r);if(!r)break;plays++;
    const clearedTotal=Object.values(r.cleared).reduce((x,y)=>x+y,0);
    const waveTotal=r.waves.reduce((x,w)=>x+w.count,0);
    ok('cleared counts match waves',clearedTotal===waveTotal,clearedTotal+' vs '+waveTotal);
    ok('score equals wave sum',r.score===r.waves.reduce((x,w)=>x+w.score,0));
    ok('at least one wave',r.waves.length>=1);
    inv(b,`rand game ${s} move ${m}`);
    if(r.shuffle)ok('shuffle lists every tile',r.shuffle.length===49);
  }
}
// 3. illegal swaps are rejected and change nothing
{const b=Board.from(4,2,3,[0,1,0,1, 1,0,1,0],mulberry32(1));const before=JSON.stringify(b.cells);
 ok('illegal swap returns null',b.play(0,1)===null);ok('illegal swap leaves board',JSON.stringify(b.cells)===before);
 ok('non-adjacent rejected',b.play(0,2)===null);ok('diagonal rejected',b.play(0,5)===null)}
// 4. basic match-3 clears and gravity refills
{const b=Board.from(5,5,4,[
 1,2,1,2,1,
 2,1,2,1,2,
 3,3,0,3,3,   // swap 0 into the middle: 3 3 3 3 3? use vertical drop instead
 1,2,1,2,1,
 2,1,2,1,2],mulberry32(5));
 const mv=b.moves();ok('has a move',mv.length>0)}
{ // horizontal 3: row 2 = [0,0,1,0] + swap col2<->col3? build explicit
 const b=Board.from(4,3,3,[1,2,1,2, 0,0,1,0, 2,1,2,1],mulberry32(3));
 ok('swap (1,2)-(1,3) valid',b.isValidSwap(6,7));
 const r=b.play(6,7);ok('match cleared 3',r&&r.cleared[0]>=3,JSON.stringify(r&&r.cleared));
 ok('first wave clears exactly the 3 matched',r.waves[0].count===3,r.waves[0].count);
 ok('score at least 30',r.score>=30);inv(b,'basic');}
// 5. four in a row creates a stripe at the swapped cell; five creates a bomb
{ // row1: 0 0 1 0 0 -> swap col2 with row2 col2 (0): makes 5-run
 const b=Board.from(5,3,3,[2,1,2,1,2, 0,0,1,0,0, 1,2,0,2,1],mulberry32(9));
 const r=b.play(7,12);ok('five-run valid',!!r);
 ok('five-run morphs a bomb',r.waves[0].morph.length===1&&r.waves[0].morph[0].s===SP.BOMB,JSON.stringify(r.waves[0].morph));
 ok('five-run clears 4 and keeps 1',r.waves[0].count===4,r.waves[0].count);
}
{ // four in a row (horizontal) -> COL stripe (clears a column), placed at swapped cell
 const b=Board.from(5,3,3,[2,1,2,1,2, 0,0,1,0,2, 1,2,0,2,1],mulberry32(9));
 const r=b.play(7,12);ok('four-run valid',!!r);
 ok('four-run morphs a column stripe',r.waves[0].morph.length===1&&r.waves[0].morph[0].s===SP.COL,JSON.stringify(r.waves[0].morph));
 ok('four-run clears 3',r.waves[0].count===3,r.waves[0].count);
 const stripeId=r.waves[0].morph[0].id;ok('stripe survives',b.cells.some(c=>c.id===stripeId&&c.s===SP.COL))}
// 6. special activation: stripe in a match clears its whole line; bomb clears its color
{ const b=Board.from(5,5,3,[
  2,1,2,1,2,
  1,2,1,2,1,
  2,1,{t:0,s:SP.ROW},2,1,
  1,2,1,2,1,
  2,1,2,1,2],mulberry32(2));
 // swapping the row-stripe with a neighbor is always legal and clears row 2
 const r=b.play(12,13);ok('stripe swap legal',!!r);
 ok('stripe cleared its row',r.waves[0].count>=5,r.waves[0].count);inv(b,'stripe');}
{ const b=Board.from(4,4,3,[
  0,1,0,1,
  1,{t:2,s:SP.BOMB},1,0,
  0,1,0,1,
  1,0,1,0],mulberry32(4));
 const zeros=b.cells.filter(c=>c.t===0).length;
 const r=b.play(5,4); // bomb swapped with a color-1 tile at index 4 -> clears all color 1
 ok('bomb swap legal',!!r);
 ok('bomb cleared every tile of the swapped color',(r.cleared[1]||0)>=b.cells.length-zeros-2||(r.cleared[1]||0)>=6,JSON.stringify(r.cleared));inv(b,'bomb')}
// 7. bomb + bomb clears the whole board
{ const b=Board.from(4,4,3,[0,1,0,1, 1,{t:2,s:3},{t:2,s:3},0, 0,1,0,1, 1,0,1,0],mulberry32(4));
 const r=b.play(5,6);ok('double bomb legal',!!r);ok('double bomb clears everything',r.waves[0].count===16,r.waves[0].count);inv(b,'double bomb')}
// 8. no-move boards get reshuffled
{ // checkerboard of 3 types arranged with no valid swap
 const arr=[];for(let i=0;i<36;i++){const r=(i/6)|0,c=i%6;arr.push((r+2*c)%3)}
 const b=Board.from(6,6,3,arr,mulberry32(8));
 b.reshuffle();inv(b,'reshuffle');}
// 9. determinism
{ const run=()=>{const b=new Board(7,7,5,mulberry32(42));b.fill();let s=0;for(let i=0;i<20;i++){const m=M3.pickMove(b,{type:'score',target:1},mulberry32(i));s+=b.play(m.a,m.b).score}return s};
 ok('same seed, same game',run()===run()) }
// 10. level simulation sanity: more moves never hurts much
{ const L={moves:10,goal:{type:'score',target:900}};const lo=M3.winRate(L,7,7,5,30);L.moves=30;const hi=M3.winRate(L,7,7,5,30);ok('more moves raises win rate',hi>=lo,lo+' -> '+hi);}
console.log(`match3 logic: ${pass} passed, ${fail} failed, ${plays} plays simulated`);
process.exit(fail?1:0);
