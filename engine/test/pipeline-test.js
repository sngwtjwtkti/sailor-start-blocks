// End-to-end pipeline test with a mock database and a mock Claude that makes mistakes on purpose.
// usage: node test/pipeline-test.js [idle|match3|runner|quiz|decline|edit|factfail ...]
const fs = require('fs');
const { chromium } = require(process.env.PW_PATH || 'playwright');
process.env.SAILOR_LEGACY_BUILD_ENGINE = 'true'; // Explicit opt-in for frozen legacy regression fixtures only.
const { runBuild } = require('../src/pipeline.js');
const J = f => JSON.parse(fs.readFileSync(__dirname + '/' + f, 'utf8'));
const EXD = n => __dirname + '/../library/examples/' + n + '/';
const PALO = { bg: '#F6E7C8', surface: '#FFF8EC', ink: '#2A1B14', accent: '#D9482B', art1: '#B5693B', art2: '#33211A', art3: '#F2E4CC', scene: '#8BCB5E' };
const openSub = (n, title, js) => ({ title, summary: 'I built ' + title + ': a complete game with its own playtest.', theme: { setting: 'a bright arcade', font: 'Baloo 2', palette: PALO }, sound: { enabled: true, style: 'soft' }, game: { files: { js: js || fs.readFileSync(EXD(n) + 'game.js', 'utf8'), css: fs.readFileSync(EXD(n) + 'style.css', 'utf8') }, playtest: JSON.parse(fs.readFileSync(EXD(n) + 'playtest.json', 'utf8')) } });
const FIX = { idle: J('sample-spec.json'), match3: J('specs/match3.json'), runner: J('specs/runner.json'), quiz: J('specs/quiz.json') };
const want = process.argv.slice(2); const run = n => !want.length || want.includes(n);
let pass = 0, fail = 0; const ok = (n, c, d) => { if (c) { pass++; console.log('  ok  ', n); } else { fail++; console.log('  FAIL', n, d === undefined ? '' : d); } };
const quiet = { info: () => {}, warn: console.warn, error: () => {} };

function mkDb() {
  const T = { games: [], messages: [], builds: [], game_versions: [], assets: [] }, uploads = {};
  const match = f => { const o = {}; f.split('&').forEach(p => { const m = p.match(/^(\w+)=eq\.(.*)$/); if (m) o[m[1]] = decodeURIComponent(m[2]); }); return r => Object.keys(o).every(k => String(r[k]) === o[k]); };
  const db = { T, uploads, q: encodeURIComponent,
    rpc: async () => ({ ok: true }),
    claim: async id => { const b = T.builds.find(x => x.id === id && x.status === 'queued'); if (!b) return null; b.status = 'running'; return { ...b }; },
    one: async (t, f) => T[t].filter(match(f))[0] || null,
    list: async (t, f) => T[t].filter(match(f)).sort((a, b) => (b.version || 0) - (a.version || 0)),
    update: async (t, f, p) => { const rows = T[t].filter(match(f)); rows.forEach(r => Object.assign(r, p)); return rows; },
    insert: async (t, row) => { T[t].push(row); return row; },
    upload: async (b, p, c) => { uploads[p] = c; return p; } };
  db.add = (id, prompt, request) => { T.games.push({ id: 'g-' + id, owner_id: 'u1', prompt, status: 'building', version: 1 }); T.messages.push({ id: 'm-' + id, progress: 0 }); T.builds.push({ id: 'b-' + id, game_id: 'g-' + id, owner_id: 'u1', worker: 'worker', status: 'queued', message_id: 'm-' + id, request: request || null }); return 'b-' + id; };
  return db;
}
// A correct answer key the mock fact-checker "knows" (it never sees the designer's key, only the question text).
function truth(spec) { const m = {}; spec.game.questions.forEach(q => { m[q.q] = q.options[q.answer]; }); return m; }
function mkClaude(opts = {}) {
  const calls = [], keyOf = truth(FIX.quiz);
  const c = { calls,
    withMeter: async (_meter, work) => work(),
    route: async (p) => { calls.push('route'); const g = opts.route || 'idle'; return { input: g === 'decline' ? { genre: 'decline', reason: 'x', note_for_user: "Sailor can't make games about that. Try another idea." } : { genre: g, reason: 'test' }, usage: { input_tokens: 10, output_tokens: 5 } }; },
    designNew: async (genre) => { calls.push('designNew:' + genre); return { input: JSON.parse(JSON.stringify(opts.design ? opts.design(genre) : FIX[genre])), usage: { input_tokens: 1000, output_tokens: 2000 } }; },
    designEdit: async (genre, p, spec, req) => { calls.push('designEdit:' + genre + ':' + req); const s = JSON.parse(JSON.stringify(spec)); delete s.id; s.title = 'Edited ' + s.title.slice(0, 14); return { input: s, usage: {} }; },
    repair: async (genre, p, spec, problems) => { calls.push('repair:' + genre); if (opts.repair) return { input: opts.repair(genre, spec, problems), usage: {} }; return { input: JSON.parse(JSON.stringify(spec)), usage: {} }; },
    review: async (p, spec, shots) => { calls.push('review:' + shots.length); const n = calls.filter(x => x.startsWith('review')).length;
      if (opts.failFirstReview && n === 1) return { input: { scores: { idea_match: 9, visual_polish: 6, readability: 8, theme_coherence: 8 }, blocking_issues: [{ problem: 'Accent clashes', fix: 'darken accent' }], summary_for_user: 'x' }, usage: {} };
      return { input: { scores: { idea_match: 9, visual_polish: 8, readability: 9, theme_coherence: 9 }, blocking_issues: [], summary_for_user: 'I built ' + spec.title + '.' }, usage: {} }; },
    drawSvg: async () => { calls.push('drawSvg'); return { input: { svg: fs.readFileSync(__dirname + '/../library/seed/galleon.2d.svg', 'utf8'), notes: 'n' }, usage: { input_tokens: 50, output_tokens: 20 } }; },
    drawModel: async () => { calls.push('drawModel'); return { input: { code: fs.readFileSync(__dirname + '/../library/seed/lighthouse.3d.js', 'utf8'), view: 'three-quarter', notes: 'n' }, usage: { input_tokens: 50, output_tokens: 20 } }; },
    reviewAsset: async () => { calls.push('reviewAsset'); return { input: { scores: { recognizable: 9, form: 8, shading: 8, color: 8, brief_match: 9, small_size: 8 }, blocking_issues: [] }, usage: { input_tokens: 30, output_tokens: 10 } }; },
    seen: [],
    converse: async (a) => { const i = c.seen.length; c.seen.push(JSON.parse(JSON.stringify(a.messages))); calls.push('converse'); const list = opts.converse || []; const sub = list[Math.min(i, list.length - 1)]; return { use: { type: 'tool_use', id: 'tu' + i, name: 'submit_game', input: sub }, usage: { input_tokens: 4000, output_tokens: 9000 } }; },
    factCheck: async (topic, qs) => { calls.push('factCheck:' + qs.length);
      const answers = qs.map((q, i) => { const idx = q.options.indexOf((opts.truthMap || keyOf)[q.q]); const known = idx >= 0;
        if (opts.wrong && opts.wrong.includes(q.q)) return { i, answer: (idx + 1) % 4, confidence: 'sure' };
        if (opts.unsure && opts.unsure.includes(q.q)) return { i, answer: idx, confidence: 'unsure', issue: 'ambiguous' };
        return known ? { i, answer: idx, confidence: 'sure' } : { i, answer: 0, confidence: 'unsure', issue: 'unknown' }; });
      return { input: { answers }, usage: { input_tokens: 500, output_tokens: 300 } }; } };
  return c;
}
async function build(browser, db, claude, id) { return runBuild(id, { db, claude, browser, log: quiet }); }

(async () => {
  const browser = await chromium.launch();
  try {
    if (run('idle')) { console.log('idle: bad contrast + long name, first review fails, repair loop');
      const db = mkDb(), bad = JSON.parse(JSON.stringify(FIX.idle)); bad.theme.palette.ink = '#9fb3c0'; bad.generators[1].name = 'The Extremely Long Fishing Net';
      const cl = mkClaude({ route: 'idle', design: () => bad, failFirstReview: true, repair: (g, spec) => { const s = JSON.parse(JSON.stringify(spec)); s.generators[1].name = 'Fishing Net'; return s; } });
      const id = db.add('i', 'a pirate idle game'); const r = await build(browser, db, cl, id);
      ok('idle build passed', r.passed && r.genre === 'idle', JSON.stringify(r));
      ok('routed first', cl.calls[0] === 'route');
      ok('repair loop ran after a failed review', cl.calls.includes('repair:idle') && cl.calls.filter(x => x.startsWith('review')).length >= 2, cl.calls.join(','));
      ok('game marked ready with genre', db.T.games[0].status === 'ready' && db.T.games[0].genre === 'idle');
      ok('uploaded final html is not a QA build', Object.entries(db.uploads).filter(([p]) => /index\.html$/.test(p)).every(([,h]) => /__SAILOR_QA__=false/.test(h)));
      ok('actual QA screenshot uploaded alongside the game', /\/v1\/thumbnail\.png$/.test(db.T.games[0].thumbnail_path) && Buffer.isBuffer(db.uploads[db.T.games[0].thumbnail_path]));
      ok('ink contrast auto-fixed', db.T.game_versions[0].manifest.spec.theme.palette.ink !== '#9fb3c0'); }

    for (const g of ['match3', 'runner']) if (run(g)) { console.log(g + ': routed and built');
      const db = mkDb(), cl = mkClaude({ route: g }); const id = db.add(g, 'an idea for ' + g); const r = await build(browser, db, cl, id);
      ok(g + ' build passed', r.passed && r.genre === g, JSON.stringify(r));
      ok(g + ' stored with its genre', db.T.games[0].genre === g && db.T.game_versions[0].manifest.genre === g);
      ok(g + ' html is that game', Object.entries(db.uploads).find(([k]) => /index\.html$/.test(k))[1].includes('"genre":"' + g + '"'));
      ok(g + ' module list recorded', db.T.game_versions[0].manifest.modules.length >= 8);
      ok(g + ' summary shown to the user', /^I built/.test(db.T.messages[0].content) && db.T.messages[0].state === 'done'); }

    if (run('quiz')) { console.log('quiz: blind fact-check drops bad questions');
      const db = mkDb(), qs = FIX.quiz.game.questions.map(q => q.q);
      const cl = mkClaude({ route: 'quiz', wrong: [qs[0], qs[1]], unsure: [qs[2]] }); const id = db.add('q', 'quiz me on space'); const r = await build(browser, db, cl, id);
      ok('quiz build passed', r.passed && r.genre === 'quiz', JSON.stringify(r));
      const kept = db.T.game_versions[0].manifest.spec.game.questions.map(q => q.q);
      ok('wrong and unsure questions were removed', !kept.includes(qs[0]) && !kept.includes(qs[1]) && !kept.includes(qs[2]) && kept.length === qs.length - 3, kept.length);
      ok('fact-check ran once on all questions', cl.calls.filter(x => x.startsWith('factCheck')).length === 1 && cl.calls.includes('factCheck:' + qs.length)); }

    if (run('factfail')) { console.log('quiz: too many rejected → Claude writes verified replacements');
      const db = mkDb(), qs = FIX.quiz.game.questions, many = qs.slice(0, 8).map(q => q.q); const extra = [];
      for (let i = 0; i < 10; i++) { const a = 31 + i * 7, b = 12 + i * 5, s = a + b; const opts = [s, s + 3, s - 4, s + 11].map(String); extra.push({ q: 'What is ' + a + ' plus ' + b + '?', options: opts, answer: 0, fact: 'Simple addition.' }); }
      const truthMap = { ...truth(FIX.quiz) }; extra.forEach(e => { truthMap[e.q] = e.options[e.answer]; });
      const cl = mkClaude({ route: 'quiz', wrong: many, truthMap, repair: (g, spec) => { const s = JSON.parse(JSON.stringify(spec)); s.game.questions = s.game.questions.concat(extra); return s; } });
      const id = db.add('f', 'quiz me on space'); const r = await build(browser, db, cl, id);
      ok('quiz recovered after rejections', r.passed, JSON.stringify(r));
      ok('repair was asked for replacements', cl.calls.includes('repair:quiz'));
      const kept = db.T.game_versions[0].manifest.spec.game.questions;
      ok('every shipped question was verified', kept.length >= 20 && kept.every(q => truthMap[q.q] === q.options[q.answer]), kept.length); }

    if (run('art')) { console.log('custom art: 2D and 3D assets drawn, shipped in the game, reused on the next build');
      const db = mkDb(), withArt = g => { const sp = JSON.parse(JSON.stringify(FIX.match3)); sp.customArt = [{ icon: sp.theme.hero, kind: '2d', brief: 'a pirate galleon with cream sails, side view, chunky and friendly' }, { icon: 'gem', kind: '3d', brief: 'a tall striped lighthouse on a rock, three-quarter view' }]; return sp; };
      const cl = mkClaude({ route: 'match3', design: withArt }); const id = db.add('a', 'a pirate puzzle'); const r = await build(browser, db, cl, id);
      ok('build passed with custom art', r.passed, JSON.stringify(r));
      const html = Object.entries(db.uploads).find(([k]) => /index\.html$/.test(k))[1];
      ok('2D art is embedded with namespaced ids', /id=\\"k[0-9a-f]{8}_/.test(html) || /k[0-9a-f]{8}_hs/.test(html));
      ok('3D art is embedded as a PNG sprite', html.includes('data:image/png;base64,'));
      ok('artist, checks and reviewer all ran', cl.calls.includes('drawSvg') && cl.calls.includes('drawModel') && cl.calls.filter(x => x === 'reviewAsset').length === 2, cl.calls.join(','));
      ok('both assets saved to the library', db.T.assets.length === 2);
      const m = db.T.game_versions[0].manifest; ok('manifest records the custom art', m.art.length === 2 && m.art.every(x => x.key && x.kind), JSON.stringify(m.art));
      ok('report lists the custom art', db.T.game_versions[0].qa_report.customArt.length === 2);
      db.T.games.push({ id: 'g-a2', owner_id: 'u1', prompt: 'another pirate puzzle', status: 'building', version: 1 }); db.T.messages.push({ id: 'm-a2', progress: 0 }); db.T.builds.push({ id: 'b-a2', game_id: 'g-a2', status: 'queued', message_id: 'm-a2' });
      const cl2 = mkClaude({ route: 'match3', design: withArt }); const r2 = await build(browser, db, cl2, 'b-a2');
      ok('second game passed', r2.passed);
      ok('second game reused the library (no drawing)', !cl2.calls.some(x => x.startsWith('draw')) && db.T.assets.length === 2, cl2.calls.join(',')); }

    if (run('open')) { console.log('open builder: any game, written from scratch, tested, published');
      const db = mkDb(), cl = mkClaude({ route: 'open', converse: [openSub('pocket-breaker', 'Pocket Breaker')] }); const id = db.add('o', 'a brick breaker with a pirate theme'); const r = await build(browser, db, cl, id);
      ok('open build passed', r.passed && r.genre === 'open', JSON.stringify(r));
      ok('routed, then the agent wrote the game (no template design call)', cl.calls[0] === 'route' && cl.calls.includes('converse') && !cl.calls.some(x => x.startsWith('designNew')), cl.calls.join(','));
      ok('the art director reviewed real screenshots', cl.calls.some(x => /^review:\d+/.test(x) && +x.split(':')[1] >= 3), cl.calls.join(','));
      const html = Object.entries(db.uploads).find(([k]) => /index\.html$/.test(k))[1]; ok('published page is the game inside the locked-down page', html.includes('Content-Security-Policy') && html.includes('Pocket Breaker') && html.includes('__SAILOR_QA__=false'));
      ok('the version stores the full code and the playtest', db.T.game_versions[0].manifest.spec.game.files.js.length > 5000 && db.T.game_versions[0].manifest.spec.game.playtest.length > 8 && db.T.game_versions[0].manifest.genre === 'open');
      ok('the games row stores a slim manifest', db.T.games[0].manifest.game.files.js.length < 100 && db.T.games[0].genre === 'open');
      ok('the player sees the builder\'s own summary', /^I built Pocket Breaker/.test(db.T.messages[0].content) && db.T.messages[0].state === 'done'); }

    if (run('openfix')) { console.log('open builder: a broken first draft is fixed from the real test report');
      const good = fs.readFileSync(EXD('pocket-breaker') + 'game.js', 'utf8'), broken = good.replace('resize(); reset(save.level % LEVELS.length);', 'resize(); reset(save.level % LEVELS.length); undefinedFunctionCall();');
      const db = mkDb(), cl = mkClaude({ route: 'open', converse: [openSub('pocket-breaker', 'Pocket Breaker', broken), openSub('pocket-breaker', 'Pocket Breaker', good)] }); const id = db.add('f', 'a brick breaker'); const r = await build(browser, db, cl, id);
      ok('passed on the second round', r.passed && cl.seen.length === 2, JSON.stringify(r) + ' rounds ' + cl.seen.length);
      const m2 = cl.seen[1], last = m2[m2.length - 1], tr = last.content[0];
      ok('round 2 received a tool_result for the exact tool_use', last.role === 'user' && tr.type === 'tool_result' && tr.tool_use_id === 'tu0', JSON.stringify(last).slice(0, 200));
      const text = tr.content.filter(c => c.type === 'text').map(c => c.text).join('\n');
      ok('the report names the real error', /undefinedFunctionCall/.test(text) && /PROBLEMS TO FIX/.test(text), text.slice(0, 400));
      ok('the report carries screenshots', tr.content.some(c => c.type === 'image' && c.source.data.length > 1000)); }

    if (run('openlint')) { console.log('open builder: code that breaks the rules is rejected before it runs');
      const good = fs.readFileSync(EXD('pocket-breaker') + 'game.js', 'utf8'), bad = good + "\nfetch('https://example.com/scores');\nlocalStorage.setItem('a','b');";
      const db = mkDb(), cl = mkClaude({ route: 'open', converse: [openSub('pocket-breaker', 'Pocket Breaker', bad), openSub('pocket-breaker', 'Pocket Breaker', good)] }); const id = db.add('l', 'a brick breaker'); const r = await build(browser, db, cl, id);
      ok('passed on round 2', r.passed && cl.seen.length === 2, JSON.stringify(r));
      const text = cl.seen[1][cl.seen[1].length - 1].content[0].content.map(c => c.text || '').join('\n');
      ok('round 2 was told exactly what was rejected and why', /rejected before it ran/.test(text) && /network calls are blocked/.test(text) && /Kit\.store/.test(text) && /external URL/.test(text), text.slice(0, 500));
      ok('no browser was used for the rejected draft (only one review)', cl.calls.filter(x => x.startsWith('review')).length === 1, cl.calls.join(',')); }

    if (run('openreview')) { console.log('open builder: a passing game can still be sent back by the art director');
      const db = mkDb(), cl = mkClaude({ route: 'open', failFirstReview: true, converse: [openSub('pocket-breaker', 'Pocket Breaker')] }); const id = db.add('r', 'a brick breaker'); const r = await build(browser, db, cl, id);
      ok('passed on round 2 after the review', r.passed && cl.seen.length === 2 && cl.calls.filter(x => x.startsWith('review')).length === 2, JSON.stringify(r) + cl.calls.join(','));
      const text = cl.seen[1][cl.seen[1].length - 1].content[0].content.map(c => c.text || '').join('\n');
      ok('the builder received the review scores and the fix', /ART DIRECTOR REVIEW/.test(text) && /Accent clashes/.test(text) && /darken accent/.test(text) && /visual polish scored 6/.test(text), text.slice(0, 600)); }

    if (run('openfail')) { console.log('open builder: a game that never plays yet pauses with everything saved, never "failed"');
      const bad = openSub('pocket-breaker', 'Pocket Breaker', "fetch('x');"), db = mkDb(), cl = mkClaude({ route: 'open', converse: [bad] }); process.env.SAILOR_OPEN_ROUNDS = '3'; const id = db.add('x', 'a brick breaker'); const r = await build(browser, db, cl, id); delete process.env.SAILOR_OPEN_ROUNDS;
      ok('kept going automatically, then paused (not failed)', r.paused && cl.seen.length === 6, JSON.stringify(r) + ' rounds ' + cl.seen.length);
      ok('the player is told it keeps going on Continue', db.T.messages[0].state === 'paused' && /Tap Continue and it keeps going/.test(db.T.messages[0].content), db.T.messages[0].content);
      ok('nothing broken was published and the game is not marked failed', db.T.games[0].status !== 'failed' && !Object.keys(db.uploads).filter(k => !/checkpoints/.test(k)).length);
      const m3 = cl.seen[2]; ok('older drafts were compacted out of the conversation', JSON.stringify(m3).includes('omitted to save space') && JSON.stringify(m3).length < 200000, JSON.stringify(m3).length); }

    if (run('openedit')) { console.log('open builder: edits continue from the stored code');
      const db = mkDb(), cl = mkClaude({ route: 'open', converse: [openSub('pocket-breaker', 'Pocket Breaker')] }); const id = db.add('e', 'a brick breaker'); const r1 = await build(browser, db, cl, id);
      ok('first build passed', r1.passed);
      db.T.builds.push({ id: 'b-e2', game_id: 'g-e', status: 'queued', message_id: 'm-e', request: 'make the paddle wider' });
      const cl2 = mkClaude({ route: 'quiz', converse: [openSub('pocket-breaker', 'Pocket Breaker')] }); const r2 = await build(browser, db, cl2, 'b-e2');
      ok('edit passed as version 2 without re-routing', r2.passed && r2.version === 2 && !cl2.calls.includes('route'), JSON.stringify(r2));
      const first = cl2.seen[0][0].content[0].text; ok('the agent was shown the current code and the request', /Here is the current game/.test(first) && /make the paddle wider/.test(first) && /pocket-breaker|Pocket Breaker/i.test(first) && first.includes('Kit.loop'), first.slice(0, 200)); }

    if (run('decline')) { console.log('decline');
      const db = mkDb(), cl = mkClaude({ route: 'decline' }); const id = db.add('d', 'something not ok'); const r = await build(browser, db, cl, id);
      ok('declined cleanly', !r.passed && db.T.messages[0].state === 'failed' && /can't make games/.test(db.T.messages[0].content), db.T.messages[0].content);
      ok('no design call was made', !cl.calls.some(x => x.startsWith('designNew')));
      ok('game left in failed state', db.T.games[0].status === 'failed'); }

    if (run('edit')) { console.log('edit keeps the game type');
      const db = mkDb(), cl = mkClaude({ route: 'match3' }); const id = db.add('e', 'a fruit puzzle'); const r1 = await build(browser, db, cl, id);
      ok('first build passed', r1.passed);
      db.T.builds.push({ id: 'b-e2', game_id: 'g-e', status: 'queued', message_id: 'm-e', request: 'make it spookier' });
      const cl2 = mkClaude({ route: 'quiz' }); const r2 = await build(browser, db, cl2, 'b-e2');
      ok('edit passed as version 2', r2.passed && r2.version === 2, JSON.stringify(r2));
      ok('edit did not re-route', !cl2.calls.includes('route') && cl2.calls.some(x => x.startsWith('designEdit:match3')), cl2.calls.join(','));
      ok('still a match-3 game', db.T.games[0].genre === 'match3' && db.T.game_versions.length === 2); }
  } finally { await browser.close(); }
  console.log(fail ? 'FAILED' : 'ALL PASSED', pass + ' passed, ' + fail + ' failed');
  process.exit(fail ? 1 : 0);
})().catch(e => { console.error(e); process.exit(1); });
