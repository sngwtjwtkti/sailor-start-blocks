// Asset studio tests: scripted mock "Claude" that makes realistic mistakes; real validator, renderer and checks.
const fs = require('fs'); const path = require('path');
process.env.SAILOR_RENDER_TIMEOUT_MS = '5000';
const { chromium } = require(process.env.PW_PATH || 'playwright');
const { makeAsset } = require('../src/assets/studio.js');
const { prepareArt } = require('../src/assets/index.js');
const seed = f => fs.readFileSync(path.join(__dirname, '..', 'library', 'seed', f), 'utf8');
let pass = 0, fail = 0; const ok = (n, c, d) => { if (c) { pass++; console.log('  ok  ', n); } else { fail++; console.log('  FAIL', n, d === undefined ? '' : d); } };
const PAL = { c1: '#B5693B', c2: '#33211A', c3: '#F2E4CC', ink: '#2A1B14', bg: '#DCE9E4', accent: '#E8572A', surface: '#FFF8EC' };
const U = { usage: { input_tokens: 100, output_tokens: 50 } };
const GOOD = { recognizable: 9, form: 8, shading: 8, color: 8, brief_match: 9, small_size: 8 };
const log = { info() {}, warn() {} };

function scripted(opts) {
  const c = { calls: [], drawn: [], reviews: 0 };
  c.drawSvg = async (a) => { const i = c.drawn.length; c.drawn.push(a); c.calls.push('drawSvg'); return { input: { svg: opts.svg[Math.min(i, opts.svg.length - 1)], notes: 'n' }, ...U }; };
  c.drawModel = async (a) => { const i = c.drawn.length; c.drawn.push(a); c.calls.push('drawModel'); const m = opts.model[Math.min(i, opts.model.length - 1)]; return { input: { code: m, view: 'three-quarter', notes: 'n' }, ...U }; };
  c.reviewAsset = async (a) => { c.reviews++; c.calls.push('review'); const r = (opts.reviews || [])[c.reviews - 1]; return { input: r || { scores: GOOD, blocking_issues: [] }, ...U }; };
  return c;
}
(async () => {
  const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
  try {
    console.log('2D: invalid markup, then too tiny, then good');
    let cl = scripted({ svg: ['<path d="M1 1"/><script>alert(1)</script>', '<circle cx="32" cy="32" r="4" fill="var(--c1)"/>', seed('lighthouse.2d.svg')] });
    let r = await makeAsset({ kind: '2d', brief: 'a striped lighthouse', palette: PAL, setting: 'harbor', claude: cl, browser, key: 'a'.repeat(24), log });
    ok('reached a passing asset after 3 rounds', r.ok && r.qa.rounds === 3, JSON.stringify(r.qa || r.reason));
    ok('validator feedback reached round 2', cl.drawn[1].problems.some(p => /forbidden markup/.test(p)), cl.drawn[1].problems);
    ok('measurement feedback reached round 3', cl.drawn[2].problems.some(p => /too small|too thin|fills/.test(p)), cl.drawn[2].problems);
    ok('round 3 was shown its own render', cl.drawn[2].prev.images.length === 2 && cl.drawn[2].prev.images[0].png.startsWith('data:image/png'));
    ok('shipped markup is namespaced and script-free', !/script|<svg/.test(r.markup) && /id="kaaaaaaaa_/.test(r.markup));
    ok('review only ran on art that passed the checks', cl.reviews === 1);

    console.log('2D: art director sends it back once');
    cl = scripted({ svg: [seed('galleon.2d.svg'), seed('galleon.2d.svg')], reviews: [{ scores: { ...GOOD, form: 5 }, blocking_issues: [{ problem: 'The hull is lopsided.', fix: 'Level the deck line.' }] }] });
    r = await makeAsset({ kind: '2d', brief: 'a pirate galleon', palette: PAL, setting: 'harbor', claude: cl, browser, key: 'b'.repeat(24), log });
    ok('second attempt accepted', r.ok && r.qa.rounds === 2, JSON.stringify(r.qa || r.reason));
    ok('review feedback was passed on with its fix', cl.drawn[1].problems.some(p => /lopsided.*Level the deck/.test(p)), cl.drawn[1].problems);

    console.log('2D: never reaches the bar');
    cl = scripted({ svg: ['<circle cx="32" cy="32" r="3" fill="var(--c1)"/>'] });
    r = await makeAsset({ kind: '2d', brief: 'something', palette: PAL, setting: 'x', claude: cl, browser, key: 'c'.repeat(24), log, rounds: 2 });
    ok('fails cleanly with a reason', !r.ok && typeof r.reason === 'string' && r.reason.length > 5, JSON.stringify(r));

    console.log('3D: code error, then endless loop, then good model');
    cl = scripted({ model: ['S.flyingSaucer(3);', 'while(true){}', seed('horse.3d.js')] });
    const t0 = Date.now();
    r = await makeAsset({ kind: '3d', brief: 'a chestnut horse standing', palette: PAL, setting: 'farm', claude: cl, browser, key: 'd'.repeat(24), log, rounds: 3 });
    ok('reached a passing model in round 3', r.ok && r.qa.rounds === 3, JSON.stringify(r.qa || r.reason));
    ok('code error was reported to the artist', /model code failed/.test(cl.drawn[1].problems[0]) && /flyingSaucer/.test(cl.drawn[1].problems[0]), cl.drawn[1].problems);
    ok('endless loop was killed and reported', /timed out/.test(cl.drawn[2].problems[0]), cl.drawn[2].problems);
    ok('whole run finished promptly despite the loop', Date.now() - t0 < 40000, Date.now() - t0);
    ok('3D result is a PNG sprite inside an image tag', /^<image href="data:image\/png;base64,/.test(r.markup) && r.code.includes('.limb('));
    ok('model renders carry measurements', r.qa.metrics.tris > 1000 && r.qa.metrics.tris < 40000, r.qa.metrics.tris);

    console.log('Library: reuse costs nothing, 3D recolors');
    const store = {};
    const db = { q: encodeURIComponent, one: async (t, f) => store[decodeURIComponent(f.split('eq.')[1])] || null, insert: async (t, row) => { store[row.key] = row; return row; }, update: async () => {} };
    const spec = { theme: { setting: 'harbor', palette: { art1: PAL.c1, art2: PAL.c2, art3: PAL.c3, ink: PAL.ink, bg: PAL.bg, accent: PAL.accent, surface: PAL.surface } }, customArt: [{ icon: 'ship', kind: '2d', brief: 'a pirate galleon, side view' }, { icon: 'tree', kind: '3d', brief: 'a chestnut horse standing, three-quarter view' }] };
    let cl2 = scripted({ svg: [seed('galleon.2d.svg')], model: [seed('horse.3d.js')] });
    let a1 = await prepareArt({ spec, claude: cl2, browser, db, log });
    ok('first run drew both assets', Object.keys(a1.art).length === 2 && cl2.calls.filter(x => x.startsWith('draw')).length >= 2, JSON.stringify(Object.keys(a1.art)));
    ok('both were saved to the library', Object.keys(store).length === 2 && Object.values(store).every(x => x.qa));
    const cl3 = scripted({ svg: ['bad'], model: ['bad'] });
    const spec2 = JSON.parse(JSON.stringify(spec)); spec2.theme.palette.art1 = '#2E6FD0'; spec2.theme.palette.bg = '#F6EBD3';
    let a2 = await prepareArt({ spec: spec2, claude: cl3, browser, db, log });
    ok('second game reused everything with zero Claude calls', cl3.calls.length === 0 && Object.keys(a2.art).length === 2 && a2.meta.every(m => m.fromLibrary), cl3.calls.join(','));
    ok('reused 3D model was re-rendered in the new palette', a2.art.tree !== a1.art.tree && a2.art.tree.startsWith('<image'));
    ok('reused 2D markup is identical (theme variables recolor it live)', a2.art.ship === a1.art.ship);

    console.log('Fallback: a failing asset never breaks the build');
    const cl4 = scripted({ svg: ['<g></g>'] });
    const a3 = await prepareArt({ spec: { ...spec, customArt: [{ icon: 'gem', kind: '2d', brief: 'a sparkling gem that will not draw' }] }, claude: cl4, browser, db: null, log });
    ok('returns no override and does not throw', Object.keys(a3.art).length === 0);
    process.env.SAILOR_CUSTOM_ART = 'off'; const a4 = await prepareArt({ spec, claude: cl4, browser, db: null, log }); delete process.env.SAILOR_CUSTOM_ART;
    ok('can be switched off', Object.keys(a4.art).length === 0);
  } finally { await browser.close(); }
  console.log(fail ? 'FAILED' : 'ALL PASSED', pass + ' passed, ' + fail + ' failed');
  process.exit(fail ? 1 : 0);
})().catch(e => { console.error(e); process.exit(1); });
