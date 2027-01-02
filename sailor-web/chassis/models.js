/* Sailor Models — procedural model registry for the drive-arena kit: vehicles, enemies, projectiles, themes.
 * A game spec names them ("vehicle":"pickup","enemy":"penguin","projectile":"snowball","theme":"snow"); no model code in games.
 * Replace a builder with a GLB loader and nothing else changes. */
(function (root) {
  "use strict"; var T = root.THREE; if (!T) { root.SailorModels = null; return; }
  var rnd = function (a, b) { return a + Math.random() * (b - a); };
  var mat = function (c, o) { return new T.MeshStandardMaterial(Object.assign({ color: c, roughness: .7, metalness: 0 }, o || {})); };
  var shadowed = function (o) { o.traverse(function (m) { if (m.isMesh) m.castShadow = true; }); return o; };
function roundedBox(w, h, d, r, mt) { const s = new T.Shape(), x = -w / 2, y = -h / 2; s.moveTo(x + r, y); s.lineTo(x + w - r, y); s.quadraticCurveTo(x + w, y, x + w, y + r); s.lineTo(x + w, y + h - r); s.quadraticCurveTo(x + w, y + h, x + w - r, y + h); s.lineTo(x + r, y + h); s.quadraticCurveTo(x, y + h, x, y + h - r); s.lineTo(x, y + r); s.quadraticCurveTo(x, y, x + r, y);
  const g = new T.ExtrudeGeometry(s, { depth: d - r, bevelEnabled: true, bevelThickness: r * .5, bevelSize: r * .5, bevelSegments: 2, curveSegments: 4 }); g.translate(0, 0, -(d - r) / 2); return new T.Mesh(g, mt); }
function buildCar(P) {
  P = P || {};
  const car = new T.Group(), body = new T.Group(); car.add(body);
  const paint = mat(P.color || "#e8322b", { roughness: .35, metalness: .25 }), dark = mat("#26282e", { roughness: .6 }), glass = mat("#9fd6ff", { roughness: .1, metalness: .6, transparent: true, opacity: .85 }), chrome = mat("#dfe4ea", { roughness: .2, metalness: .9 });
  const lower = roundedBox(2.0, .75, 3.9, .22, paint); lower.position.y = .72; body.add(lower);
  const cab = roundedBox(1.7, .75, 2.0, .28, paint); cab.position.set(0, 1.28, -.25); body.add(cab);
  const win = roundedBox(1.74, .5, 1.5, .18, glass); win.position.set(0, 1.34, -.25); win.scale.set(1.02, 1, 1.0); body.add(win);
  const stripe = new T.Mesh(new T.BoxGeometry(.5, .04, 3.7), mat("#ffffff", { roughness: .4 })); stripe.position.set(0, 1.12, 0); body.add(stripe);
  const bump = (z) => { const b = new T.Mesh(new T.BoxGeometry(2.0, .22, .22), chrome); b.position.set(0, .5, z); body.add(b); }; bump(2.0); bump(-2.0);
  const hl = mat("#fff6c2", { emissive: "#ffe9a0", emissiveIntensity: 1.2 }), tl = mat("#ff3b3b", { emissive: "#ff2020", emissiveIntensity: .9 });
  for (const sx of [-.7, .7]) { const l = new T.Mesh(new T.SphereGeometry(.2, 10, 8), hl); l.position.set(sx, .85, 2.0); l.scale.z = .6; body.add(l); const t = new T.Mesh(new T.BoxGeometry(.38, .2, .08), tl); t.position.set(sx, .85, -2.03); body.add(t); }
  const grille = new T.Mesh(new T.BoxGeometry(1.0, .28, .06), dark); grille.position.set(0, .66, 2.04); body.add(grille);
  const spoiler = new T.Mesh(new T.BoxGeometry(1.8, .08, .5), dark); spoiler.position.set(0, 1.55, -1.75); body.add(spoiler);
  for (const sx of [-.7, .7]) { const s = new T.Mesh(new T.BoxGeometry(.08, .35, .1), dark); s.position.set(sx, 1.38, -1.75); body.add(s); }
  // driver (a tiny cartoon head so you see someone driving)
  const head = new T.Mesh(new T.SphereGeometry(.3, 14, 12), mat("#f3c79b")); head.position.set(-.3, 1.55, -.25); body.add(head);
  const cap = new T.Mesh(new T.SphereGeometry(.31, 14, 8, 0, 6.28, 0, 1.2), mat("#2f6fe0")); cap.position.copy(head.position); cap.position.y += .05; body.add(cap);
  const wheels = [], wg = new T.CylinderGeometry(.42, .42, .34, 18); wg.rotateZ(Math.PI / 2); const hubg = new T.CylinderGeometry(.2, .2, .36, 10); hubg.rotateZ(Math.PI / 2);
  for (const [x, z, front] of [[-1.0, 1.25, 1], [1.0, 1.25, 1], [-1.0, -1.25, 0], [1.0, -1.25, 0]]) {
    const pivot = new T.Group(); pivot.position.set(x, .42, z); const spin = new T.Group(); pivot.add(spin);
    spin.add(new T.Mesh(wg, mat("#17181c", { roughness: .9 })), new T.Mesh(hubg, chrome)); car.add(pivot); wheels.push({ pivot, spin, front });
  }
  shadowed(car); car.userData = { body, wheels }; return car;
}

  // ----- draw-call baking: merge a rig node's opaque meshes into one vertex-colored mesh per material class -----
  var BAKE_MATS = {};
  function bake(node, nested, skip) {
    node.updateMatrixWorld(true); var inv = new T.Matrix4().copy(node.matrixWorld).invert(), list = [], skipSet = skip || [];
    (nested ? (function () { var a = []; node.traverse(function (o) { if (o !== node) a.push(o); }); return a; })() : node.children).forEach(function (o) {
      if (!o.isMesh || skipSet.indexOf(o) >= 0) return; var m = o.material; if (!m || !m.isMeshStandardMaterial || m.transparent || (m.emissiveIntensity > 0 && m.emissive.getHex() !== 0)) return; list.push(o);
    });
    var groups = {};
    list.forEach(function (o) {
      var key = o.material.metalness > .1 ? "metal" : "matte", g = o.geometry.index ? o.geometry.toNonIndexed() : o.geometry.clone();
      g.applyMatrix4(new T.Matrix4().multiplyMatrices(inv, o.matrixWorld)); var n = g.attributes.position.count, col = new Float32Array(n * 3), c = o.material.color;
      for (var i = 0; i < n; i++) { col[i * 3] = c.r; col[i * 3 + 1] = c.g; col[i * 3 + 2] = c.b; }
      var out = new T.BufferGeometry(); out.setAttribute("position", g.attributes.position); out.setAttribute("normal", g.attributes.normal); out.setAttribute("color", new T.BufferAttribute(col, 3));
      (groups[key] = groups[key] || { rough: key === "metal" ? .4 : .85, metal: key === "metal" ? .25 : 0, geos: [] }).geos.push(out);
      o.parent.remove(o);
    });
    Object.keys(groups).forEach(function (key) {
      var G = groups[key], total = 0; G.geos.forEach(function (g) { total += g.attributes.position.count; });
      var pos = new Float32Array(total * 3), nor = new Float32Array(total * 3), col = new Float32Array(total * 3), off = 0;
      G.geos.forEach(function (g) { pos.set(g.attributes.position.array, off * 3); nor.set(g.attributes.normal.array, off * 3); col.set(g.attributes.color.array, off * 3); off += g.attributes.position.count; });
      var geo = new T.BufferGeometry(); geo.setAttribute("position", new T.BufferAttribute(pos, 3)); geo.setAttribute("normal", new T.BufferAttribute(nor, 3)); geo.setAttribute("color", new T.BufferAttribute(col, 3));
      var mk = BAKE_MATS[key] = BAKE_MATS[key] || new T.MeshStandardMaterial({ vertexColors: true, roughness: G.rough, metalness: G.metal });
      var mesh = new T.Mesh(geo, mk); node.add(mesh);
    });
    return node;
  }
  function bakeRig(u) { bake(u.m, false, [u.tail]); bake(u.head, true); u.arms.forEach(function (a) { bake(a, true); }); u.legs.forEach(function (l) { bake(l, true); }); }
  function vehicle(id, color) {
    var car = buildCar({ color: color || (id === "taxi" ? "#ffc82e" : id === "pickup" ? "#2f7fe0" : "#e8322b") });
    var body = car.userData.body;
    if (id === "taxi") { var sign = new T.Mesh(new T.BoxGeometry(.7, .22, .35), mat("#fff6c2", { emissive: "#ffe9a0", emissiveIntensity: .8 })); sign.position.set(0, 1.78, -.25); body.add(sign); }
    if (id === "pickup") { // raised cab, flat bed with rails, bigger wheels
      body.scale.set(1.05, 1.15, 1); body.position.y = .12; var bed = new T.Mesh(new T.BoxGeometry(1.8, .12, 1.5), mat("#2a2d33")); bed.position.set(0, 1.0, -1.35); body.add(bed);
      [-.9, .9].forEach(function (x) { var r = new T.Mesh(new T.BoxGeometry(.1, .45, 1.5), mat(color || "#2f7fe0")); r.position.set(x, 1.22, -1.35); body.add(r); });
      car.userData.wheels.forEach(function (w) { w.spin.scale.setScalar(1.18); w.pivot.position.y = .5; });
    }
    bake(car.userData.body, true); car.userData.wheels.forEach(function (w) { bake(w.spin, true); });
    shadowed(car); car.traverse(function (c) { if (c.isMesh && (c.material.transparent || c.material.emissiveIntensity > 0)) c.castShadow = false; }); return car;
  }
  // ----- enemies (same rig interface: userData {m, head, arms[2], legs[2], tail}) -----
const fur = mat("#8a5a34", { roughness: .95 }), furDark = mat("#5e3b1f", { roughness: .95 }), face = mat("#e9c49a", { roughness: .8 }), eyeM = mat("#101010"), whiteM = mat("#ffffff");
const sph = (r, ws = 12, hs = 10) => new T.SphereGeometry(r, ws, hs), M = {
  body: sph(.55), head: sph(.46), muzzle: sph(.24, 10, 8), ear: sph(.2, 8, 6), eye: sph(.07, 6, 6), arm: new T.CapsuleGeometry(.12, .5, 3, 8), leg: new T.CapsuleGeometry(.14, .45, 3, 8), tail: new T.TorusGeometry(.35, .06, 6, 12, 4.2)
};
function monkey() {
  const g = new T.Group(), m = new T.Group(); g.add(m);
  const body = new T.Mesh(M.body, fur); body.scale.set(1, 1.15, .9); body.position.y = 1.0; m.add(body);
  const belly = new T.Mesh(M.body, face); belly.scale.set(.7, .8, .5); belly.position.set(0, .97, .3); m.add(belly);
  const head = new T.Group(); head.position.y = 1.85; m.add(head);
  const hd = new T.Mesh(M.head, fur); head.add(hd);
  const fc = new T.Mesh(M.head, face); fc.scale.set(.78, .72, .5); fc.position.set(0, -.02, .26); head.add(fc);
  const mz = new T.Mesh(M.muzzle, face); mz.scale.set(1.05, .75, .8); mz.position.set(0, -.14, .42); head.add(mz);
  const mouth = new T.Mesh(new T.BoxGeometry(.2, .035, .02), eyeM); mouth.position.set(0, -.2, .6); head.add(mouth);
  for (const s of [-1, 1]) { const e = new T.Mesh(M.ear, furDark); e.position.set(s * .5, .05, 0); e.scale.set(.7, 1, .5); head.add(e); const ei = new T.Mesh(M.ear, face); ei.scale.set(.45, .65, .3); ei.position.set(s * .53, .05, .04); head.add(ei);
    const ew = new T.Mesh(M.eye, whiteM); ew.scale.setScalar(1.7); ew.position.set(s * .17, .1, .45); head.add(ew); const ep = new T.Mesh(M.eye, eyeM); ep.position.set(s * .17, .1, .52); head.add(ep); }
  const arms = [-1, 1].map(s => { const p = new T.Group(); p.position.set(s * .62, 1.45, 0); const a = new T.Mesh(M.arm, fur); a.position.y = -.35; p.add(a); m.add(p); return p; });
  const legs = [-1, 1].map(s => { const p = new T.Group(); p.position.set(s * .32, .55, 0); const l = new T.Mesh(M.leg, fur); l.position.y = -.2; p.add(l); const f = new T.Mesh(M.ear, furDark); f.scale.set(1.1, .6, 1.5); f.position.set(0, -.55, .1); p.add(f); m.add(p); return p; });
  const tail = new T.Mesh(M.tail, fur); tail.position.set(0, .9, -.45); tail.rotation.set(0, Math.PI / 2, 0); m.add(tail);
  g.userData = { m, head, arms, legs, tail }; bakeRig(g.userData); shadowed(g); return g;
}
  function penguin() {
    var g = new T.Group(), m = new T.Group(); g.add(m); var blk = mat("#1d2330", { roughness: .8 }), wht = mat("#f4f7fb", { roughness: .85 }), org = mat("#ff9a1f", { roughness: .6 }), eye = mat("#101010"), ew = mat("#ffffff");
    var body = new T.Mesh(sph(.62, 14, 12), blk); body.scale.set(1, 1.35, .95); body.position.y = 1.0; m.add(body);
    var belly = new T.Mesh(sph(.6, 14, 12), wht); belly.scale.set(.78, 1.12, .6); belly.position.set(0, .98, .26); m.add(belly);
    var head = new T.Group(); head.position.y = 1.95; m.add(head); var hd = new T.Mesh(sph(.42, 12, 10), blk); hd.scale.set(1, .95, .95); head.add(hd);
    var cheek = new T.Mesh(sph(.3, 10, 8), wht); cheek.scale.set(1, .8, .6); cheek.position.set(0, -.08, .24); head.add(cheek);
    var beak = new T.Mesh(new T.ConeGeometry(.14, .34, 8), org); beak.rotation.x = Math.PI / 2; beak.position.set(0, -.05, .55); head.add(beak);
    [-1, 1].forEach(function (s) { var w = new T.Mesh(sph(.075, 8, 6), ew); w.scale.setScalar(1.6); w.position.set(s * .16, .1, .36); head.add(w); var p = new T.Mesh(sph(.07, 6, 6), eye); p.position.set(s * .16, .1, .42); head.add(p); });
    var arms = [-1, 1].map(function (s) { var p = new T.Group(); p.position.set(s * .6, 1.5, 0); var a = new T.Mesh(sph(.2, 8, 6), blk); a.scale.set(.45, 1.5, .8); a.position.y = -.35; p.add(a); m.add(p); return p; });
    var legs = [-1, 1].map(function (s) { var p = new T.Group(); p.position.set(s * .3, .5, 0); var f = new T.Mesh(sph(.2, 8, 6), org); f.scale.set(1.1, .45, 1.7); f.position.set(0, -.3, .15); p.add(f); m.add(p); return p; });
    var tail = new T.Mesh(sph(.2, 8, 6), blk); tail.position.set(0, .55, -.55); tail.scale.set(.8, .5, 1.2); m.add(tail);
    g.userData = { m: m, head: head, arms: arms, legs: legs, tail: tail }; bakeRig(g.userData); shadowed(g); return g;
  }
  function alien() {
    var g = new T.Group(), m = new T.Group(); g.add(m); var skin = mat("#7be26a", { roughness: .55 }), dark = mat("#0a0f0a", { roughness: .2, metalness: .3 }), glow = mat("#ff4fd8", { emissive: "#ff2fc8", emissiveIntensity: 1.2 });
    var body = new T.Mesh(sph(.5, 12, 10), skin); body.scale.set(.9, 1.2, .8); body.position.y = 1.05; m.add(body);
    var head = new T.Group(); head.position.y = 1.9; m.add(head); var hd = new T.Mesh(sph(.62, 14, 12), skin); hd.scale.set(1.1, .9, .95); head.add(hd);
    [-1, 1].forEach(function (s) { var e = new T.Mesh(sph(.2, 10, 8), dark); e.scale.set(.8, 1.3, .5); e.position.set(s * .28, 0, .5); e.rotation.z = -s * .4; head.add(e);
      var st = new T.Mesh(new T.CylinderGeometry(.03, .03, .5, 6), skin); st.position.set(s * .25, .78, 0); st.rotation.z = -s * .3; head.add(st); var bl = new T.Mesh(sph(.1, 8, 6), glow); bl.position.set(s * .36, 1.02, 0); head.add(bl); });
    var arms = [-1, 1].map(function (s) { var p = new T.Group(); p.position.set(s * .5, 1.45, 0); var a = new T.Mesh(new T.CapsuleGeometry(.07, .6, 3, 6), skin); a.position.y = -.35; p.add(a); m.add(p); return p; });
    var legs = [-1, 1].map(function (s) { var p = new T.Group(); p.position.set(s * .22, .55, 0); var l = new T.Mesh(new T.CapsuleGeometry(.09, .5, 3, 6), skin); l.position.y = -.2; p.add(l); var f = new T.Mesh(sph(.14, 8, 6), skin); f.scale.set(1.1, .5, 1.6); f.position.set(0, -.55, .1); p.add(f); m.add(p); return p; });
    var tail = new T.Group(); tail.position.set(0, .9, -.4); m.add(tail);
    g.userData = { m: m, head: head, arms: arms, legs: legs, tail: tail }; bakeRig(g.userData); shadowed(g); return g;
  }
  var ENEMIES = { monkey: monkey, penguin: penguin, alien: alien };
  // ----- projectiles -----
  function projectile(id) {
    var g = new T.Group(), m;
    if (id === "snowball") { m = new T.Mesh(sph(.38, 12, 10), mat("#f4f8ff", { roughness: .9, emissive: "#8fb4ff", emissiveIntensity: .25 })); }
    else if (id === "tomato") { m = new T.Mesh(sph(.38, 12, 10), mat("#e8321f", { roughness: .45, emissive: "#600", emissiveIntensity: .2 })); var lf = new T.Mesh(new T.ConeGeometry(.2, .12, 6), mat("#3a9a2a")); lf.position.y = .36; g.add(lf); }
    else if (id === "rock") { m = new T.Mesh(new T.DodecahedronGeometry(.42, 0), mat("#8d9096", { roughness: .95 })); }
    else { m = new T.Mesh((function () { var q = new T.TorusGeometry(.34, .1, 8, 14, 2.3); q.rotateZ(-1.15); return q; })(), mat("#ffd21f", { roughness: .5, emissive: "#6a4a00", emissiveIntensity: .25 })); m.scale.setScalar(1.6); var tip = new T.Mesh(sph(.06, 6, 6), mat("#4a3418")); tip.position.set(.2, .5, 0); g.add(tip); }
    g.add(m); shadowed(g); return g;
  }
  // ----- themes: ground palette, props, fog and sky -----
  var THEMES = {
    meadow: { ground: ["#5faa3c", "#4f9a32", "#74bb4a", "#69b043", "#468a2c"], base: "#5faa3c", flowers: ["#ffffff", "#ffe36b", "#ff9ec0"], patch: "#a47a4a", tree: "round", hue: [.24, .34, .5, .65, .3, .42], fog: "#bcdcf5", skyTop: [.06, .30, .85], skyHor: [.62, .82, 1.0], fence: "#b98a52", bush: "#3f8f2e" },
    snow: { ground: ["#e8f1fa", "#d8e6f3", "#f5f9fd", "#cfe0ee", "#ffffff"], base: "#e8f1fa", flowers: ["#bfe3ff", "#ffffff"], patch: "#9cc3e3", tree: "pine", hue: [.38, .46, .35, .5, .22, .32], fog: "#d7e6f3", skyTop: [.20, .42, .80], skyHor: [.80, .88, .97], fence: "#8a6a4a", bush: "#cfe3f2" },
    desert: { ground: ["#e2b872", "#d4a85f", "#efc886", "#c9984f", "#e8c07c"], base: "#e2b872", flowers: ["#ff8f5a", "#ffd37a"], patch: "#b9854a", tree: "cactus", hue: [.28, .36, .4, .5, .35, .45], fog: "#f1dcc0", skyTop: [.10, .38, .82], skyHor: [.95, .86, .72], fence: "#9a6a3a", bush: "#8a9a3a" }
  };
  root.SailorModels = { vehicle: vehicle, enemy: function (id) { return (ENEMIES[id] || monkey)(); }, projectile: projectile, themes: THEMES, theme: function (id) { return THEMES[id] || THEMES.meadow; }, roundedBox: roundedBox };
})(typeof window !== "undefined" ? window : globalThis);
