// Sailor3D Live: render, animate, pick, collide, fog, mirror, load.
const fs = require('fs'); const path = require('path');
const { chromium } = require(process.env.PW_PATH || 'playwright');
const LIB = fs.readFileSync(path.join(__dirname, '..', 'library', 'shared', 'sailor3d.js'), 'utf8');
let pass = 0, fail = 0; const ok = (n, c, d) => { if (c) { pass++; console.log('  ok  ', n); } else { fail++; console.log('  FAIL', n, d === undefined ? '' : d); } };
(async () => {
  const b = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
  const ctx = await b.newContext({ viewport: { width: 390, height: 700 } }); const page = await ctx.newPage();
  const errs = []; page.on('pageerror', e => errs.push(e.message));
  await page.setContent("<body style='margin:0'><canvas id=c style='width:390px;height:600px;display:block'></canvas></body>");
  await page.addScriptTag({ content: LIB });
  const R = await page.evaluate(() => {
    const out = {}, P = { c1: '#E8572A', c2: '#6B3E26', c3: '#FFF3D6', ink: '#1D2B3A', bg: '#BFE7F2', accent: '#E8572A' };
    const cv = document.getElementById('c'), w = new Sailor3D.World(cv, { palette: P, fog: { color: '#BFE7F2', near: 8, far: 40 }, background: '#BFE7F2' });
    const px = (x, y) => { const g = w.gl, d = new Uint8Array(4); g.readPixels(Math.floor(x * w.dpr), Math.floor((cv.clientHeight - y) * w.dpr), 1, 1, g.RGBA, g.UNSIGNED_BYTE, d); return [...d]; };
    const diff = (a, b) => Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]);
    w.box(40, 0.2, 80, { pos: [0, -0.1, -20], color: 'c3' });                       // ground
    const cube = w.box(1.2, 1.2, 1.2, { pos: [0, 0.6, 0], color: 'c1' });
    w.blob(0.9, { pos: [0, 0.03, 0] });
    const far = w.box(2, 2, 2, { pos: [0, 1, -34], color: 'c1' });
    w.camera.pos = [0, 3.2, 6]; w.camera.target = [0, 0.8, 0];
    w.render(); out.size = [cv.width, cv.height];
    out.bgPixel = px(5, 5); const cp = w.project([0, 0.6, 0.62]); out.cubePixel = px(cp[0], cp[1]);
    out.cubeTopOrange = out.cubePixel[0] > 120 && out.cubePixel[2] < 150;
    const before = px(195, 330); cube.setPos(1.5, 0.6, 0); w.render(); const after = px(195, 330); out.moved = diff(before, after);
    // picking: project a ground point to the screen, then ray it back
    cube.setPos(0, 0.6, 0); const sp = w.project([1.5, 0, -2]); const back = w.ground(sp[0], sp[1], 0); out.pick = [sp[2], back && +(back[0]).toFixed(3), back && +(back[1]).toFixed(3)];
    // collision
    const a = w.box(1, 1, 1, { pos: [10, 0.5, 0] }), c2 = w.box(1, 1, 1, { pos: [10.9, 0.5, 0] }), d = w.box(1, 1, 1, { pos: [13, 0.5, 0] });
    out.hit = [w.hit(a, c2), w.hit(a, d), w.hit(a, c2, 0.15)];
    // hide / remove
    const solo = w.box(1, 1, 1, { pos: [0, 0.5, 2.5], color: 'c2' }); w.render(); const withSolo = px(195, 520); solo.show(false); w.render(); const without = px(195, 520); out.hideChanges = diff(withSolo, without);
    solo.show(true); const tris0 = (w.render(), w.stats.tris); solo.remove(); w.render(); out.removeTris = [tris0, w.stats.tris];
    // fog: the far cube should be tinted toward the fog color, the near one not
    const fp = w.project([0, 1, -34]); out.fogFar = diff(px(fp[0], fp[1]), out.bgPixel);
    // mirrored parts still render solid
    const mir = w.box(1.2, 1.2, 1.2, { pos: [-1.8, 0.6, 0], scale: [-1, 1, 1], color: 'c1' }); w.render(); const mp = w.project([-1.8, 0.6, 0]); out.mirror = px(mp[0], mp[1]);
    // colors
    out.badColor = (() => { const bad = w.box(1, 1, 1, { color: 'nope' }); try { w.render(); return 'no error'; } catch (e) { return e.message; } finally { bad.remove(); } })();
    // load test: 300 shapes, shared geometry
    const g = w.group(); for (let i = 0; i < 300; i++) g.sphere(0.3, { pos: [(i % 20) - 10, 0.3, -(i / 20 | 0) * 2 - 4], color: i % 2 ? 'c1' : 'c2' });
    const t0 = performance.now(); for (let i = 0; i < 5; i++) w.render(); out.ms = (performance.now() - t0) / 5; out.draws = w.stats.draws;
    out.cacheKeys = Object.keys(w.cache).length;
    return out;
  });
  ok('canvas sized to the screen', R.size[0] >= 390 && R.size[1] >= 600, R.size);
  ok('background color drawn', R.bgPixel[2] > 200 && R.bgPixel[0] < 230, R.bgPixel);
  ok('a lit orange cube is drawn', R.cubeTopOrange, R.cubePixel);
  ok('moving a node changes the next frame', R.moved > 60, R.moved);
  ok('picking inverts projection (ground ray)', R.pick[0] && Math.abs(R.pick[1] - 1.5) < 0.02 && Math.abs(R.pick[2] + 2) < 0.02, R.pick);
  ok('collision: overlap, gap, and shrink forgiveness', R.hit[0] === true && R.hit[1] === false && R.hit[2] === false, R.hit);
  ok('hiding a node removes it from the frame', R.hideChanges > 60, R.hideChanges);
  ok('removing a node drops its triangles', R.removeTris[1] < R.removeTris[0], R.removeTris);
  ok('fog blends distant objects toward the horizon color', R.fogFar < 90, R.fogFar);
  ok('mirrored (negative scale) parts render solid', R.mirror[0] > 100 && R.mirror[2] < 140, R.mirror);
  ok('unknown colors give a helpful error', /unknown color 'nope'/.test(R.badColor), R.badColor);
  ok('300 shapes share a handful of GPU geometries', R.cacheKeys < 12, R.cacheKeys);
  ok('300 shapes render in a sane time on software GL', R.ms < 400, Math.round(R.ms) + 'ms');
  ok('no script errors', errs.length === 0, errs);
  await b.close();
  console.log(fail ? 'FAILED' : 'ALL PASSED', pass + ' passed, ' + fail + ' failed'); process.exit(fail ? 1 : 0);
})().catch(e => { console.error(e); process.exit(1); });
