// Open QA tests: real games must pass; deliberately broken games must be caught with actionable messages.
const fs = require('fs'); const path = require('path');
const { chromium } = require(process.env.PW_PATH || 'playwright');
const { assemble } = require('../src/assemble.js'); const { runOpenQA } = require('../src/open/qa.js'); const { lint } = require('../src/open/lint.js');
const EX = n => path.join(__dirname, '..', 'library', 'examples', n);
const want = process.argv.slice(2); const run = n => !want.length || want.includes(n);
let pass = 0, fail = 0; const ok = (n, c, d) => { if (c) { pass++; console.log('  ok  ', n); } else { fail++; console.log('  FAIL', n, d === undefined ? '' : d); } };
const PAL = { bg: '#F6E7C8', surface: '#FFF8EC', ink: '#2A1B14', accent: '#D9482B', art1: '#B5693B', art2: '#33211A', art3: '#F2E4CC', scene: '#8BCB5E' };
const mk = (js, playtest, css, html) => ({ id: 't', genre: 'open', title: 'Test Game', fit: 'direct', theme: { setting: 'x', font: 'Baloo 2', hero: 'star', palette: PAL }, sound: { enabled: true, style: 'soft' }, monetization: { iap: [] }, game: { files: { js, css: css || '', html: html || '' }, playtest } });
const real = n => mk(fs.readFileSync(EX(n) + '/game.js', 'utf8'), JSON.parse(fs.readFileSync(EX(n) + '/playtest.json', 'utf8')), fs.readFileSync(EX(n) + '/style.css', 'utf8'));
async function qa(b, spec) { return runOpenQA(b, assemble(spec, { qa: true }).html, spec); }
const has = (r, re) => r.failures.some(f => re.test(f));
// a tiny good canvas game to mutate
const GOOD = `Kit.mount(document.getElementById('app'));const c=document.createElement('canvas');c.style.cssText='position:absolute;inset:0;width:100%;height:100%';document.getElementById('app').appendChild(c);const x=c.getContext('2d');let score=0,t=0;
c.width=c.clientWidth;c.height=c.clientHeight;c.addEventListener('pointerdown',()=>{score++});
Kit.loop(dt=>{t+=dt;x.fillStyle='#BDE6F2';x.fillRect(0,0,c.width,c.height);for(let i=0;i<12;i++){x.fillStyle=['#D9482B','#2E6FD0','#4FA83D','#F2C230'][i%4];x.fillRect(20+i*28,100+Math.sin(t*3+i)*40,22,22+score)}x.fillStyle='#2A1B14';x.font='28px sans-serif';x.fillText('Score '+score,20,60)});
Kit.hooks({state:()=>({score,mode:'play'}),act:()=>{}});`;
const PT = [{ do: 'wait', ms: 300 }, { do: 'assert', expr: 'state.score===0' }, { do: 'tap', x: .5, y: .5 }, { do: 'tap', x: .5, y: .5 }, { do: 'assert', expr: 'state.score===2', msg: 'each tap scores' }, { do: 'assert', expr: 'state.mode==="play"' }];
(async () => {
  const b = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
  try {
    let r;
    if (run('real')) { console.log('REAL GAMES');
    r = await qa(b, real('horse-dash')); ok('Horse Dash (3D) passes the full playtest', r.passed, r.failures); ok('  it measured performance and state', r.perf && r.perf.fps > 0 && r.perf.tris > 5000 && r.finalState, JSON.stringify(r.perf)); ok('  and produced screenshots', r.screenshots.length >= 4, r.screenshots.map(s => s.name));
    fs.mkdirSync('/tmp/open-qa', { recursive: true }); r.screenshots.forEach(s => fs.writeFileSync('/tmp/open-qa/hd-' + s.name + '.png', Buffer.from(s.png, 'base64')));
    r = await qa(b, real('pocket-breaker')); ok('Pocket Breaker (2D) passes the full playtest', r.passed, r.failures); r.screenshots.forEach(s => fs.writeFileSync('/tmp/open-qa/pb-' + s.name + '.png', Buffer.from(s.png, 'base64')));
    r = await qa(b, mk(GOOD, PT)); ok('a minimal good game passes', r.passed, r.failures); }

    if (run('frozen')) { console.log('A GAME THAT FREEZES MID-PLAY');
    const t0 = Date.now(); r = await qa(b, mk(GOOD.replace("act:()=>{}", "act:()=>{for(;;){}}"), [{ do: 'wait', ms: 200 }, { do: 'act', name: 'shoot', msg: 'arrows kill frogs' }, { do: 'assert', expr: 'state.score===0' }]));
    ok('a step that freezes the page fails the playtest instead of hanging', !r.passed && has(r, /stopped responding for 20 seconds/), r.failures); ok('  and finishes in bounded time', Date.now() - t0 < 60000, Date.now() - t0); }

    if (run('broken1')) { console.log('BROKEN GAMES ARE CAUGHT (1)');
    r = await qa(b, mk(GOOD + "\nthrow new Error('boom at start');", PT)); ok('uncaught error at startup', !r.passed && has(r, /boom at start/), r.failures);
    r = await qa(b, mk("Kit.mount(document.getElementById('app'));Kit.hooks({state:()=>({score:0,mode:'play'}),act:()=>{}});", PT)); ok('blank screen', has(r, /first screen is not blank/), r.failures);
    const t0 = Date.now(); r = await qa(b, mk('while(true){}', PT)); ok('endless loop at startup', has(r, /freeze/) && Date.now() - t0 < 100000, r.failures + ' ' + (Date.now() - t0));
    r = await qa(b, mk(GOOD + "\nsetTimeout(()=>{new Image().src='https://evil.example/steal.png'},200);", PT)); ok('loading something from outside (CSP)', has(r, /nothing is loaded from outside/), r.failures);
    }
    if (run('broken2')) { console.log('BROKEN GAMES ARE CAUGHT (2)');
    r = await qa(b, mk(GOOD.replace("c.addEventListener('pointerdown',()=>{score++});", ""), PT)); ok('game that ignores input fails the assertion with its state', has(r, /each tap scores.*State|each tap scores.*state/i) && has(r, /"score":0/), r.failures);
    r = await qa(b, mk(GOOD + "\nconst bb=document.createElement('button');bb.textContent='x';bb.style.cssText='position:absolute;left:10px;top:10px;width:18px;height:18px;z-index:9';document.getElementById('app').appendChild(bb);", PT)); ok('tap targets that are too small', has(r, /too small to tap/), r.failures);
    r = await qa(b, mk(GOOD + "\nconst d=document.createElement('div');d.textContent='Score: '+(0/0);d.style.cssText='position:absolute;left:10px;top:10px;z-index:9';document.getElementById('app').appendChild(d);", PT)); ok('NaN shown on screen', has(r, /broken value shown/), r.failures);
    r = await qa(b, mk(GOOD.replace("Kit.loop(dt=>{", "Kit.loop(dt=>{let q=0;for(let i=0;i<300000000;i++)q+=i%7;"), PT)); ok('far too slow per frame', has(r, /performance: only/), JSON.stringify(r.perf) + r.failures);
    r = await qa(b, mk(GOOD + "\nsetTimeout(()=>window['al'+'ert']('hi'),300);", PT)); ok('browser dialog', has(r, /browser dialog/), r.failures);
    r = await qa(b, mk(GOOD, [{ do: 'tap', x: .5, y: .5 }, { do: 'assert', expr: 'state.score===1' }])); ok('thin playtest is rejected', has(r, /at least 3 assert/), r.failures);
    r = await qa(b, mk(GOOD, PT.concat([{ do: 'assert', expr: 'state.score===' }]))); ok('syntax error in an assert is reported before running', has(r, /syntax error/), r.failures);
    r = await qa(b, mk(GOOD, PT.concat([{ do: 'click', text: 'Nonexistent' }]))); ok('clicking a missing button is reported', has(r, /no visible button with the text 'Nonexistent'/), r.failures);
    r = await qa(b, mk(GOOD, PT.concat([{ do: 'assert', expr: 'state.score===99', msg: 'impossible', within: 300 }]))); ok('failed assertion includes the message and state', has(r, /impossible\) failed.*"score":2/), r.failures);

    }
    if (run('lint')) { console.log('LINT');
    const L = js => lint({ js, css: '', html: '' });
    ok('fetch is rejected', L("fetch('/x')").some(e => /network/.test(e)));
    ok('syntax error identifies the invalid source line', L("let a=1;\nlet b=;").some(e => /syntax error.*\bline 2\b/i.test(e)), L("let a=1;\nlet b=;"));
    ok('direct localStorage is rejected with the right advice', L("localStorage.setItem('a',1)").some(e => /Kit\.store/.test(e)));
    ok('eval and string timers are rejected', L("setTimeout('x()',10)").length && L("eval('1')").length);
    ok('external URLs are rejected, fonts allowed', L("const u='https://cdn.evil.com/a.js'").length === 1 && L("const f='https://fonts.googleapis.com/css2'").length === 0);
    ok('comments are not flagged', L("// we never call fetch(\nlet a=1;").length === 0);
    ok('imports are rejected', L("import x from 'y';").length > 0);
    ok('clean game code passes lint', L(fs.readFileSync(EX('horse-dash') + '/game.js', 'utf8')).length === 0 && L(fs.readFileSync(EX('pocket-breaker') + '/game.js', 'utf8')).length === 0, L(fs.readFileSync(EX('horse-dash') + '/game.js', 'utf8')));
    }
  } finally { await b.close(); }
  console.log(fail ? 'FAILED' : 'ALL PASSED', pass + ' passed, ' + fail + ' failed'); process.exit(fail ? 1 : 0);
})().catch(e => { console.error(e); process.exit(1); });
