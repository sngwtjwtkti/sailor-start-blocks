/* Sailor3D v1.0: a small 3D toolkit that turns model code into clean, consistent sprites.
   Runs in a browser page (headless Chromium on the worker). No dependencies.
   Model code receives S (the scene builder) and P (the palette). See MODEL_API in src/assets/prompts.js. */
(function (root) {
  "use strict";
  var D2R = Math.PI / 180, MAX_TRIS = 60000;

  /* ---------- math (column-major 4x4) ---------- */
  function mIdent() { return [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]; }
  function mMul(a, b) { var o = new Array(16), i, j, k, s; for (i = 0; i < 4; i++) for (j = 0; j < 4; j++) { s = 0; for (k = 0; k < 4; k++) s += a[k * 4 + j] * b[i * 4 + k]; o[i * 4 + j] = s; } return o; }
  function mTRS(pos, rot, scl) {
    var T = mIdent(); T[12] = pos[0]; T[13] = pos[1]; T[14] = pos[2];
    var a = rot[0] * D2R, b = rot[1] * D2R, c = rot[2] * D2R, ca = Math.cos(a), sa = Math.sin(a), cb = Math.cos(b), sb = Math.sin(b), cc = Math.cos(c), sc = Math.sin(c);
    var Rx = [1, 0, 0, 0, 0, ca, sa, 0, 0, -sa, ca, 0, 0, 0, 0, 1], Ry = [cb, 0, -sb, 0, 0, 1, 0, 0, sb, 0, cb, 0, 0, 0, 0, 1], Rz = [cc, sc, 0, 0, -sc, cc, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
    var S = [scl[0], 0, 0, 0, 0, scl[1], 0, 0, 0, 0, scl[2], 0, 0, 0, 0, 1];
    return mMul(mMul(mMul(mMul(T, Ry), Rx), Rz), S);
  }
  function xf(m, x, y, z) { return [m[0] * x + m[4] * y + m[8] * z + m[12], m[1] * x + m[5] * y + m[9] * z + m[13], m[2] * x + m[6] * y + m[10] * z + m[14]]; }
  function normalMat(m) {
    var a = m[0], b = m[4], c = m[8], d = m[1], e = m[5], f = m[9], g = m[2], h = m[6], i = m[10];
    var C = [e * i - f * h, f * g - d * i, d * h - e * g, c * h - b * i, a * i - c * g, b * g - a * h, b * f - c * e, c * d - a * f, a * e - b * d];
    var det = a * C[0] + b * C[1] + c * C[2];
    return { C: C, det: det };
  }
  function norm3(v) { var l = Math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]) || 1; return [v[0] / l, v[1] / l, v[2] / l]; }
  function cross(a, b) { return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]; }
  function dot(a, b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }

  /* ---------- colors ---------- */
  function parseHex(h) { h = String(h).trim(); if (h[0] !== "#") return null; if (h.length === 4) h = "#" + h[1] + h[1] + h[2] + h[2] + h[3] + h[3]; if (!/^#[0-9a-fA-F]{6}$/.test(h)) return null; var n = parseInt(h.slice(1), 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255]; }
  function toHex(c) { return "#" + c.map(function (x) { return Math.max(0, Math.min(255, Math.round(x))).toString(16).padStart(2, "0"); }).join(""); }
  function mixC(a, b, t) { var x = parseHex(a), y = parseHex(b); return toHex(x.map(function (v, i) { return v + (y[i] - v) * t; })); }
  function shadeC(c, amt) { return amt >= 0 ? mixC(c, "#ffffff", Math.min(1, amt)) : mixC(c, "#000000", Math.min(1, -amt)); }

  /* ---------- geometry (each returns {p,n,t}: positions, normals, triangle index list) ---------- */
  function G() { return { p: [], n: [], t: [] }; }
  function addV(g, p, n) { g.p.push(p[0], p[1], p[2]); g.n.push(n[0], n[1], n[2]); return g.p.length / 3 - 1; }
  function boxG(w, h, d) {
    var g = G(), hx = w / 2, hy = h / 2, hz = d / 2;
    [[[1, 0, 0], [0, 1, 0], [0, 0, 1]], [[-1, 0, 0], [0, 0, 1], [0, 1, 0]], [[0, 1, 0], [0, 0, 1], [1, 0, 0]], [[0, -1, 0], [1, 0, 0], [0, 0, 1]], [[0, 0, 1], [1, 0, 0], [0, 1, 0]], [[0, 0, -1], [0, 1, 0], [1, 0, 0]]].forEach(function (f) {
      var n = f[0], u = f[1], v = f[2], c = [n[0] * hx, n[1] * hy, n[2] * hz], su = [u[0] * hx, u[1] * hy, u[2] * hz], sv = [v[0] * hx, v[1] * hy, v[2] * hz];
      var q = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(function (s) { return addV(g, [c[0] + s[0] * su[0] + s[1] * sv[0], c[1] + s[0] * su[1] + s[1] * sv[1], c[2] + s[0] * su[2] + s[1] * sv[2]], n); });
      g.t.push(q[0], q[1], q[2], q[0], q[2], q[3]);
    });
    return g;
  }
  // Revolve a profile [[r,y],...] (bottom to top). hard: each profile segment keeps its own normal (cylinders, cones).
  function latheG(prof, seg, hard) {
    var g = G(), S = Math.max(3, Math.min(64, seg | 0)), rings = [], k, j;
    if (prof.length < 2) throw new Error("lathe needs at least 2 profile points");
    if (prof[0][1] > prof[prof.length - 1][1]) prof = prof.slice().reverse();
    function nrm(a, b) { var dr = b[0] - a[0], dy = b[1] - a[1], l = Math.sqrt(dr * dr + dy * dy) || 1; return [dy / l, -dr / l]; }
    if (hard) {
      for (k = 0; k < prof.length - 1; k++) { var nn = nrm(prof[k], prof[k + 1]); rings.push({ r: prof[k][0], y: prof[k][1], n: nn }); rings.push({ r: prof[k + 1][0], y: prof[k + 1][1], n: nn }); }
    } else {
      for (k = 0; k < prof.length; k++) {
        var a = prof[Math.max(0, k - 1)], b = prof[Math.min(prof.length - 1, k + 1)], nn2 = nrm(a, b);
        rings.push({ r: prof[k][0], y: prof[k][1], n: nn2 });
      }
    }
    var idx = [];
    for (k = 0; k < rings.length; k++) {
      idx[k] = [];
      for (j = 0; j <= S; j++) { var th = j / S * Math.PI * 2, c = Math.cos(th), s = Math.sin(th); idx[k][j] = addV(g, [rings[k].r * c, rings[k].y, rings[k].r * s], [rings[k].n[0] * c, rings[k].n[1], rings[k].n[0] * s]); }
    }
    for (k = 0; k < rings.length - 1; k++) {
      if (hard && k % 2 === 0) { /* segment pair */ } else if (hard) continue;
      for (j = 0; j < S; j++) { g.t.push(idx[k][j], idx[k + 1][j], idx[k + 1][j + 1], idx[k][j], idx[k + 1][j + 1], idx[k][j + 1]); }
    }
    return g;
  }
  function sphereG(r, seg) { var S = Math.max(4, Math.min(48, seg | 0)), prof = [], i; for (i = 0; i <= S; i++) { var a = -Math.PI / 2 + i / S * Math.PI; prof.push([Math.max(0, Math.cos(a)) * r, Math.sin(a) * r]); } prof[0][0] = 0; prof[prof.length - 1][0] = 0; return latheG(prof, S * 2, false); }
  function cylG(rt, rb, h, seg) { var prof = [[0, -h / 2], [rb, -h / 2], [rt, h / 2], [0, h / 2]]; if (rb <= 0) prof.splice(0, 2, [0, -h / 2]); if (rt <= 0) prof.splice(prof.length - 2, 2, [0, h / 2]); return latheG(prof, seg, true); }
  function capG(r, h, seg) { var S = Math.max(4, Math.min(32, seg | 0)), prof = [], i; for (i = 0; i <= S / 2; i++) { var a = -Math.PI / 2 + i / (S / 2) * (Math.PI / 2); prof.push([Math.cos(a) * r, -h / 2 + Math.sin(a) * r]); } for (i = 0; i <= S / 2; i++) { var b = i / (S / 2) * (Math.PI / 2); prof.push([Math.cos(b) * r, h / 2 + Math.sin(b) * r]); } prof[0][0] = 0; prof[prof.length - 1][0] = 0; return latheG(prof, S * 2, false); }
  function torusG(R, r, seg, tube) {
    var g = G(), S = Math.max(6, Math.min(64, seg | 0)), T = Math.max(4, Math.min(32, tube | 0)), idx = [], i, j;
    for (i = 0; i <= S; i++) { idx[i] = []; var u = i / S * Math.PI * 2; for (j = 0; j <= T; j++) { var v = j / T * Math.PI * 2, cx = Math.cos(u), cz = Math.sin(u), nx = Math.cos(v) * cx, ny = Math.sin(v), nz = Math.cos(v) * cz; idx[i][j] = addV(g, [(R + r * Math.cos(v)) * cx, r * ny, (R + r * Math.cos(v)) * cz], [nx, ny, nz]); } }
    for (i = 0; i < S; i++) for (j = 0; j < T; j++) g.t.push(idx[i][j], idx[i + 1][j], idx[i + 1][j + 1], idx[i][j], idx[i + 1][j + 1], idx[i][j + 1]);
    return g;
  }
  function earClip(pts) {
    var n = pts.length, V = [], i, out = [];
    for (i = 0; i < n; i++) V.push(i);
    function area(a, b, c) { return (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]); }
    function inTri(p, a, b, c) { return area(a, b, p) >= 0 && area(b, c, p) >= 0 && area(c, a, p) >= 0; }
    var guard = 0;
    while (V.length > 3 && guard++ < 1000) {
      var clipped = false;
      for (i = 0; i < V.length; i++) {
        var a = V[(i + V.length - 1) % V.length], b = V[i], c = V[(i + 1) % V.length];
        if (area(pts[a], pts[b], pts[c]) <= 1e-9) continue;
        var ok = true; for (var k = 0; k < V.length; k++) { var q = V[k]; if (q === a || q === b || q === c) continue; if (inTri(pts[q], pts[a], pts[b], pts[c])) { ok = false; break; } }
        if (ok) { out.push([a, b, c]); V.splice(i, 1); clipped = true; break; }
      }
      if (!clipped) break;
    }
    if (V.length === 3) out.push([V[0], V[1], V[2]]);
    return out;
  }
  function prismG(pts, depth) {
    if (!pts || pts.length < 3) throw new Error("prism needs at least 3 points");
    var g = G(), n = pts.length, hz = depth / 2, ar = 0, i;
    for (i = 0; i < n; i++) { var a = pts[i], b = pts[(i + 1) % n]; ar += a[0] * b[1] - b[0] * a[1]; }
    if (ar < 0) pts = pts.slice().reverse();
    var tris = earClip(pts);
    var f = pts.map(function (p) { return addV(g, [p[0], p[1], hz], [0, 0, 1]); }), bk = pts.map(function (p) { return addV(g, [p[0], p[1], -hz], [0, 0, -1]); });
    tris.forEach(function (t) { g.t.push(f[t[0]], f[t[1]], f[t[2]], bk[t[0]], bk[t[1]], bk[t[2]]); });
    for (i = 0; i < n; i++) {
      var p0 = pts[i], p1 = pts[(i + 1) % n], dx = p1[0] - p0[0], dy = p1[1] - p0[1], l = Math.sqrt(dx * dx + dy * dy) || 1, nn = [dy / l, -dx / l, 0];
      var v0 = addV(g, [p0[0], p0[1], hz], nn), v1 = addV(g, [p1[0], p1[1], hz], nn), v2 = addV(g, [p1[0], p1[1], -hz], nn), v3 = addV(g, [p0[0], p0[1], -hz], nn);
      g.t.push(v0, v1, v2, v0, v2, v3);
    }
    return g;
  }

  /* ---------- scene graph ---------- */
  function Node(o, geo) { this.o = o || {}; this.kids = []; this.geo = geo || null; }
  var MESHES = {
    box: function (a, o) { return boxG(num(a[0], 1), num(a[1], 1), num(a[2], 1)); },
    sphere: function (a, o) { return sphereG(num(a[0], 0.5), o.seg || (o.flat ? 6 : 12)); },
    cyl: function (a, o) { return cylG(num(a[0], 0.5), num(a[1], 0.5), num(a[2], 1), o.seg || (o.flat ? 6 : 16)); },
    cone: function (a, o) { return cylG(0, num(a[0], 0.5), num(a[1], 1), o.seg || (o.flat ? 6 : 16)); },
    capsule: function (a, o) { return capG(num(a[0], 0.25), num(a[1], 0.5), o.seg || (o.flat ? 6 : 10)); },
    torus: function (a, o) { return torusG(num(a[0], 0.5), num(a[1], 0.15), o.seg || (o.flat ? 8 : 24), o.tube || (o.flat ? 5 : 10)); },
    prism: function (a, o) { return prismG(a[0], num(a[1], 0.3)); },
    wedge: function (a, o) { var w = num(a[0], 1), h = num(a[1], 1); return prismG([[-w / 2, -h / 2], [w / 2, -h / 2], [-w / 2, h / 2]], num(a[2], 1)); },
    lathe: function (a, o) { return latheG(a[0], o.seg || (o.flat ? 8 : 20), !!o.hard); }
  };
  function num(v, d) { return typeof v === "number" && isFinite(v) ? v : d; }
  Object.keys(MESHES).forEach(function (k) {
    Node.prototype[k] = function () {
      var args = Array.prototype.slice.call(arguments), o = args.length && args[args.length - 1] && typeof args[args.length - 1] === "object" && !Array.isArray(args[args.length - 1]) ? args.pop() : {};
      var n = new Node(o, { kind: k, args: args }); n.parent = this; this.kids.push(n); return n;
    };
  });
  Node.prototype.group = function (o) { var n = new Node(o); n.parent = this; this.kids.push(n); return n; };
  // Live-world helpers: move, turn, scale, hide and remove a node (and everything inside it).
  Node.prototype.setPos = function (x, y, z) { this.o.pos = [x, y, z]; return this; };
  Node.prototype.setRot = function (x, y, z) { this.o.rot = [x, y, z]; return this; };
  Node.prototype.setScale = function (x, y, z) { this.o.scale = y == null ? x : [x, y, z]; return this; };
  Node.prototype.show = function (on) { this.o.hidden = on === false; return this; };
  Node.prototype.remove = function () { if (this.parent) { var i = this.parent.kids.indexOf(this); if (i > -1) this.parent.kids.splice(i, 1); this.parent = null; } return this; };
  // A tapered tube from point a to point b with radius ra at a and rb at b. Rounded ends by default (round:false for flat ends).
  Node.prototype.limb = function (a, b, ra, rb, o) {
    o = o || {}; var dx = b[0] - a[0], dy = b[1] - a[1], dz = b[2] - a[2], len = Math.sqrt(dx * dx + dy * dy + dz * dz);
    if (len < 1e-6) throw new Error("limb: the two points are the same");
    var g = this.group({ color: o.color, flat: o.flat, shine: o.shine, emissive: o.emissive }), seg = o.seg;
    g.cyl(rb, ra, len, { pos: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2], rot: [Math.acos(Math.max(-1, Math.min(1, dy / len))) / D2R, Math.atan2(dx, dz) / D2R, 0], seg: seg });
    if (o.round !== false) { g.sphere(ra, { pos: a, seg: seg }); g.sphere(rb, { pos: b, seg: seg }); }
    return g;
  };

  // Models face +x: "side" is the profile, "front" looks at the +x face, "back" at the -x end.
  var VIEWS = { "three-quarter": [35, 22], side: [0, 8], front: [90, 8], back: [-90, 8], top: [0, 72], iso: [45, 35], "three-quarter-left": [145, 22] };

  function Scene(palette, size) {
    var self = this; this.palette = palette; this.size = size || 256; this.root = new Node({});
    this.cam = { view: "three-quarter" }; this.outlineOpts = { width: 1, color: null }; this.groundShadow = true; this.margin = 0.09; this.bgHint = null;
    ["box", "sphere", "cyl", "cone", "capsule", "torus", "prism", "wedge", "lathe", "group", "limb"].forEach(function (k) { self[k] = function () { return self.root[k].apply(self.root, arguments); }; });
    this.color = function (c) { return self.resolve(c); };
    this.shade = function (c, a) { return shadeC(self.resolve(c), a); };
    this.mix = function (a, b, t) { return mixC(self.resolve(a), self.resolve(b), t); };
    this.camera = function (o) { if (typeof o === "string") o = { view: o }; self.cam = Object.assign(self.cam, o || {}); };
    this.outline = function (w, c) { self.outlineOpts = { width: w == null ? 1 : w, color: c || null }; };
    this.shadow = function (on) { self.groundShadow = on !== false; };
    this.mesh = null;
  }
  Scene.prototype.resolve = function (c) {
    if (!c) return null; if (this.palette[c]) return this.palette[c];
    if (parseHex(c)) return c.length === 4 ? "#" + c[1] + c[1] + c[2] + c[2] + c[3] + c[3] : c.toLowerCase();
    throw new Error("unknown color '" + c + "'. Use a hex like #c0392b or one of: " + Object.keys(this.palette).join(", "));
  };
  Scene.prototype.build = function () {
    var self = this, P = [], N = [], C = [], M = [], HN = [], tris = 0, minB = [1e9, 1e9, 1e9], maxB = [-1e9, -1e9, -1e9];
    function walk(node, pm, inherit) {
      if (node.o && node.o.hidden) return;
      var o = node.o || {}, pos = o.pos || [0, 0, 0], rot = o.rot || [0, 0, 0], sc = o.scale == null ? [1, 1, 1] : (typeof o.scale === "number" ? [o.scale, o.scale, o.scale] : o.scale);
      var m = mMul(pm, mTRS(pos, rot, sc)), inh = { color: o.color || inherit.color, flat: o.flat != null ? o.flat : inherit.flat, shine: o.shine != null ? o.shine : inherit.shine, emissive: o.emissive != null ? o.emissive : inherit.emissive };
      if (node.geo) {
        var oo = Object.assign({}, o, { flat: inh.flat }), g = MESHES[node.geo.kind](node.geo.args, oo);
        var col = parseHex(self.resolve(inh.color || "c1")).map(function (v) { return v / 255; }), nm = normalMat(m), flip = nm.det < 0, sgn = nm.det < 0 ? -1 : 1;
        var wp = [], wn = [], i;
        for (i = 0; i < g.p.length; i += 3) {
          var q = xf(m, g.p[i], g.p[i + 1], g.p[i + 2]); wp.push(q);
          var n0 = [g.n[i], g.n[i + 1], g.n[i + 2]], C9 = nm.C; wn.push(norm3([sgn * (C9[0] * n0[0] + C9[1] * n0[1] + C9[2] * n0[2]), sgn * (C9[3] * n0[0] + C9[4] * n0[1] + C9[5] * n0[2]), sgn * (C9[6] * n0[0] + C9[7] * n0[1] + C9[8] * n0[2])]));
        }
        for (i = 0; i < g.t.length; i += 3) {
          var a = g.t[i], b = g.t[i + 1], c = g.t[i + 2], pa = wp[a], pb = wp[b], pc = wp[c];
          var fn = cross([pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]], [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]]), len = Math.sqrt(dot(fn, fn));
          if (len < 1e-9) continue;
          var avg = [wn[a][0] + wn[b][0] + wn[c][0], wn[a][1] + wn[b][1] + wn[c][1], wn[a][2] + wn[b][2] + wn[c][2]];
          var order = dot(fn, avg) < 0 ? [a, c, b] : [a, b, c], fnn = [fn[0] / len, fn[1] / len, fn[2] / len];
          if (dot(fn, avg) < 0) fnn = [-fnn[0], -fnn[1], -fnn[2]];
          order.forEach(function (vi) {
            var pp = wp[vi], nn = inh.flat ? fnn : wn[vi];
            P.push(pp[0], pp[1], pp[2]); N.push(nn[0], nn[1], nn[2]); C.push(col[0], col[1], col[2]); M.push(inh.shine == null ? 0.15 : inh.shine, inh.emissive || 0);
            for (var k = 0; k < 3; k++) { if (pp[k] < minB[k]) minB[k] = pp[k]; if (pp[k] > maxB[k]) maxB[k] = pp[k]; }
          });
          tris++; if (tris > MAX_TRIS) throw new Error("too many triangles (limit " + MAX_TRIS + "). Use fewer parts or lower seg values");
        }
      }
      node.kids.forEach(function (k) { walk(k, m, inh); });
    }
    walk(this.root, mIdent(), { color: "c1", flat: false, shine: 0.15, emissive: 0 });
    if (!tris) throw new Error("the model is empty: add at least one shape");
    // hull normals for outlines: average normals of coincident positions
    var map = {}, vcount = P.length / 3, i, key;
    for (i = 0; i < vcount; i++) { key = Math.round(P[i * 3] * 2000) + "," + Math.round(P[i * 3 + 1] * 2000) + "," + Math.round(P[i * 3 + 2] * 2000); var e = map[key] || (map[key] = [0, 0, 0]); e[0] += N[i * 3]; e[1] += N[i * 3 + 1]; e[2] += N[i * 3 + 2]; }
    for (i = 0; i < vcount; i++) { key = Math.round(P[i * 3] * 2000) + "," + Math.round(P[i * 3 + 1] * 2000) + "," + Math.round(P[i * 3 + 2] * 2000); var h = norm3(map[key]); HN.push(h[0], h[1], h[2]); }
    this.mesh = { P: new Float32Array(P), N: new Float32Array(N), C: new Float32Array(C), M: new Float32Array(M), HN: new Float32Array(HN), tris: tris, min: minB, max: maxB };
    return this.mesh;
  };

  var VS = "attribute vec3 aP;attribute vec3 aN;attribute vec3 aC;attribute vec2 aM;attribute vec3 aH;uniform mat4 uVP;uniform float uOW;uniform float uHull;varying vec3 vN;varying vec3 vC;varying vec2 vM;void main(){vec3 p=aP+(uHull>.5?aH*uOW:vec3(0.));gl_Position=uVP*vec4(p,1.);vN=aN;vC=aC;vM=aM;}";
  var FS = "precision highp float;varying vec3 vN;varying vec3 vC;varying vec2 vM;uniform vec3 uL;uniform vec3 uV;uniform vec3 uOC;uniform float uHull;" +
    "void main(){if(uHull>.5){gl_FragColor=vec4(uOC,1.);return;}" +
    "vec3 N=normalize(vN);float k=dot(N,uL)*.5+.5;float s=smoothstep(.27,.33,k)*.5+smoothstep(.56,.62,k)*.5;" +
    "vec3 tint=mix(vec3(.60,.64,.82),vec3(1.03,1.0,.96),s);vec3 col=vC*tint;" +
    "float up=N.y*.5+.5;col*=.90+.10*up;" +
    "vec3 H=normalize(uL+uV);float sp=pow(max(dot(N,H),0.),38.);sp=smoothstep(.55,.62,sp)*vM.x;col+=vec3(sp*.5);" +
    "float r=pow(1.-max(dot(N,uV),0.),3.);col+=r*.07*vec3(.8,.9,1.);" +
    "col=mix(col,min(vC*1.18+.04,1.),vM.y);gl_FragColor=vec4(clamp(col,0.,1.),1.);}";

  Scene.prototype.render = function (override) {
    var mesh = this.mesh || this.build(), cam = Object.assign({}, this.cam, override || {}), size = this.size, SS = 2, W = size * SS;
    var vw = VIEWS[cam.view] || VIEWS["three-quarter"], yaw = (cam.yaw != null ? cam.yaw : vw[0]) * D2R, pitch = (cam.pitch != null ? cam.pitch : vw[1]) * D2R;
    var dir = [Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), Math.cos(yaw) * Math.cos(pitch)], f = [-dir[0], -dir[1], -dir[2]], r = norm3(cross(f, [0, 1, 0])), u = cross(r, f);
    var ctr = [(mesh.min[0] + mesh.max[0]) / 2, (mesh.min[1] + mesh.max[1]) / 2, (mesh.min[2] + mesh.max[2]) / 2], dist = 10 + 3 * Math.max(mesh.max[0] - mesh.min[0], mesh.max[1] - mesh.min[1], mesh.max[2] - mesh.min[2]);
    var eye = [ctr[0] + dir[0] * dist, ctr[1] + dir[1] * dist, ctr[2] + dir[2] * dist];
    var xs = [1e9, -1e9], ys = [1e9, -1e9], zs = [1e9, -1e9], i;
    for (i = 0; i < mesh.P.length; i += 3) { var d = [mesh.P[i] - eye[0], mesh.P[i + 1] - eye[1], mesh.P[i + 2] - eye[2]], x = dot(d, r), y = dot(d, u), z = dot(d, f); if (x < xs[0]) xs[0] = x; if (x > xs[1]) xs[1] = x; if (y < ys[0]) ys[0] = y; if (y > ys[1]) ys[1] = y; if (z < zs[0]) zs[0] = z; if (z > zs[1]) zs[1] = z; }
    if (this.groundShadow) { // frame the soft ground shadow too, so it never touches the edge
      var fr0 = Math.max(mesh.max[0] - mesh.min[0], mesh.max[2] - mesh.min[2]) / 2 * 0.88, fc0 = [ctr[0], mesh.min[1], ctr[2]], dd0 = [fc0[0] - eye[0], fc0[1] - eye[1], fc0[2] - eye[2]];
      var ryw = Math.max(fr0 * 0.22, fr0 * Math.sin(Math.max(0.1, pitch)) * 0.95), xc0 = dot(dd0, r), yc0 = dot(dd0, u);
      xs[0] = Math.min(xs[0], xc0 - fr0); xs[1] = Math.max(xs[1], xc0 + fr0); ys[0] = Math.min(ys[0], yc0 - ryw); ys[1] = Math.max(ys[1], yc0 + ryw);
    }
    var span = Math.max(xs[1] - xs[0], ys[1] - ys[0]), half = span / 2 * (1 + this.margin * 2) + 1e-6, cx = (xs[0] + xs[1]) / 2, cy = (ys[0] + ys[1]) / 2, zmid = (zs[0] + zs[1]) / 2, zh = (zs[1] - zs[0]) / 2 * 1.05 + 0.01;
    var re = dot(r, eye), ue = dot(u, eye), fe = dot(f, eye);
    var VP = [r[0] / half, u[0] / half, f[0] / zh, 0, r[1] / half, u[1] / half, f[1] / zh, 0, r[2] / half, u[2] / half, f[2] / zh, 0, -(re + cx) / half, -(ue + cy) / half, -(fe + zmid) / zh, 1];
    var cv = document.createElement("canvas"); cv.width = W; cv.height = W;
    var gl = cv.getContext("webgl", { alpha: true, antialias: true, premultipliedAlpha: false, preserveDrawingBuffer: true });
    if (!gl) throw new Error("WebGL is not available");
    function sh(type, src) { var s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error("shader: " + gl.getShaderInfoLog(s)); return s; }
    var pr = gl.createProgram(); gl.attachShader(pr, sh(gl.VERTEX_SHADER, VS)); gl.attachShader(pr, sh(gl.FRAGMENT_SHADER, FS)); gl.linkProgram(pr); if (!gl.getProgramParameter(pr, gl.LINK_STATUS)) throw new Error("link: " + gl.getProgramInfoLog(pr));
    gl.useProgram(pr);
    function attr(name, data, n) { var b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b); gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW); var l = gl.getAttribLocation(pr, name); gl.enableVertexAttribArray(l); gl.vertexAttribPointer(l, n, gl.FLOAT, false, 0, 0); }
    attr("aP", mesh.P, 3); attr("aN", mesh.N, 3); attr("aC", mesh.C, 3); attr("aM", mesh.M, 2); attr("aH", mesh.HN, 3);
    var U = function (n) { return gl.getUniformLocation(pr, n); };
    // light from upper left, slightly toward the camera
    var L = norm3([-0.55 * r[0] + 0.75 * u[0] - 0.35 * f[0], -0.55 * r[1] + 0.75 * u[1] - 0.35 * f[1], -0.55 * r[2] + 0.75 * u[2] - 0.35 * f[2]]);
    gl.uniformMatrix4fv(U("uVP"), false, new Float32Array(VP)); gl.uniform3fv(U("uL"), L); gl.uniform3fv(U("uV"), dir);
    var maxDim = Math.max(mesh.max[0] - mesh.min[0], mesh.max[1] - mesh.min[1], mesh.max[2] - mesh.min[2]);
    var oc = this.outlineOpts.color ? parseHex(this.resolve(this.outlineOpts.color)) : parseHex(shadeC(this.palette.ink || "#222222", 0)), ow = this.outlineOpts.width * 0.011 * maxDim;
    gl.uniform3fv(U("uOC"), new Float32Array(oc.map(function (v) { return v / 255; }))); gl.uniform1f(U("uOW"), ow);
    gl.viewport(0, 0, W, W); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT); gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LESS); gl.enable(gl.CULL_FACE);
    var n = mesh.P.length / 3;
    if (this.outlineOpts.width > 0) { gl.uniform1f(U("uHull"), 1); gl.cullFace(gl.FRONT); gl.drawArrays(gl.TRIANGLES, 0, n); }
    gl.uniform1f(U("uHull"), 0); gl.cullFace(gl.BACK); gl.drawArrays(gl.TRIANGLES, 0, n);
    var out = document.createElement("canvas"); out.width = size; out.height = size; var c2 = out.getContext("2d"); c2.imageSmoothingEnabled = true; c2.imageSmoothingQuality = "high";
    if (this.groundShadow) {
      var ppu = W / (2 * half) / SS, fc = [ctr[0], mesh.min[1], ctr[2]], dd = [fc[0] - eye[0], fc[1] - eye[1], fc[2] - eye[2]];
      var sx = ((dot(dd, r) - cx) / half + 1) / 2 * size, sy = (1 - ((dot(dd, u) - cy) / half + 1) / 2) * size;
      var fr = Math.max(mesh.max[0] - mesh.min[0], mesh.max[2] - mesh.min[2]) / 2 * 0.88, rx = Math.max(4, fr * ppu * SS / SS), ry = Math.max(rx * 0.22, rx * Math.sin(Math.max(0.1, pitch)) * 0.95);
      c2.save(); c2.translate(sx, sy); c2.scale(1, ry / rx); var gr = c2.createRadialGradient(0, 0, 0, 0, 0, rx); gr.addColorStop(0, "rgba(20,24,40,.30)"); gr.addColorStop(.7, "rgba(20,24,40,.16)"); gr.addColorStop(1, "rgba(20,24,40,0)"); c2.fillStyle = gr; c2.beginPath(); c2.arc(0, 0, rx, 0, Math.PI * 2); c2.fill(); c2.restore();
    }
    c2.drawImage(cv, 0, 0, size, size);
    var lose = gl.getExtension("WEBGL_lose_context"); if (lose) lose.loseContext();
    return { canvas: out, dataURL: out.toDataURL("image/png"), tris: mesh.tris, bounds: { min: mesh.min, max: mesh.max }, view: cam.view };
  };

  // Run model code. Returns a built Scene or throws with a message the artist can act on.
  function run(code, palette, size) {
    var sc = new Scene(palette, size);
    var fn; try { fn = new Function("S", "P", '"use strict";\n' + code); } catch (e) { throw new Error("syntax error in model code: " + e.message); }
    try { fn(sc, palette); } catch (e) { throw new Error("model code failed: " + e.message); }
    sc.build(); return sc;
  }

  /* ====================================================================================
     Sailor3D Live: a real-time 3D world for games. Same modeling API as the sprite renderer,
     plus a moving camera, per-frame animation, fog, screen-space outlines, blob shadows,
     ray picking and box collision helpers.
     ==================================================================================== */
  var LVS = "attribute vec3 aP;attribute vec3 aN;attribute vec3 aH;uniform mat4 uVP;uniform mat4 uM;uniform mat3 uNM;uniform float uHull;uniform float uOW;uniform float uAsp;varying vec3 vN;varying vec3 vW;varying vec3 vP;" +
    "void main(){vec4 w=uM*vec4(aP,1.);vec4 c=uVP*w;if(uHull>.5){vec3 hn=normalize(uNM*aH);vec4 cn=uVP*vec4(hn,0.);vec2 d=normalize(vec2(cn.x*uAsp,cn.y)+vec2(1e-6));c.xy+=vec2(d.x/uAsp,d.y)*uOW*c.w;}gl_Position=c;vN=normalize(uNM*aN);vW=w.xyz;vP=aP;}";
  var LFS = "precision highp float;varying vec3 vN;varying vec3 vW;varying vec3 vP;uniform vec3 uL;uniform vec3 uCam;uniform vec3 uCol;uniform vec2 uME;uniform float uAlpha;uniform float uUnlit;uniform float uHull;uniform vec3 uOC;uniform vec3 uFogC;uniform vec2 uFog;uniform float uBlob;" +
    "void main(){vec3 col;float a=1.;" +
    "if(uHull>.5){col=uOC;}else if(uUnlit>.5){col=uCol;a=uAlpha;if(uBlob>0.){a*=smoothstep(uBlob,uBlob*.12,length(vP.xz));}}" +
    "else{vec3 N=normalize(vN);vec3 V=normalize(uCam-vW);float k=dot(N,uL)*.5+.5;float s=smoothstep(.27,.33,k)*.5+smoothstep(.56,.62,k)*.5;vec3 tint=mix(vec3(.60,.64,.82),vec3(1.03,1.0,.96),s);col=uCol*tint;col*=.90+.10*(N.y*.5+.5);" +
    "vec3 H=normalize(uL+V);float sp=pow(max(dot(N,H),0.),38.);sp=smoothstep(.55,.62,sp)*uME.x;col+=vec3(sp*.5);float r=pow(1.-max(dot(N,V),0.),3.);col+=r*.07*vec3(.8,.9,1.);col=mix(col,min(uCol*1.18+.04,1.),uME.y);}" +
    "float f=clamp((distance(uCam,vW)-uFog.x)/max(uFog.y-uFog.x,.001),0.,1.);col=mix(col,uFogC,f*f);gl_FragColor=vec4(clamp(col,0.,1.),a);}";

  function cross3(a, b) { return cross(a, b); }
  function lookAtM(eye, tgt) {
    var f = norm3([tgt[0] - eye[0], tgt[1] - eye[1], tgt[2] - eye[2]]), up = Math.abs(f[1]) > 0.999 ? [0, 0, -1] : [0, 1, 0], r = norm3(cross3(f, up)), u = cross3(r, f);
    return { m: [r[0], u[0], -f[0], 0, r[1], u[1], -f[1], 0, r[2], u[2], -f[2], 0, -dot(r, eye), -dot(u, eye), dot(f, eye), 1], f: f, r: r, u: u };
  }
  function perspM(fovDeg, asp, near, far) { var f = 1 / Math.tan(fovDeg * D2R / 2); return [f / asp, 0, 0, 0, 0, f, 0, 0, 0, 0, (far + near) / (near - far), -1, 0, 0, 2 * far * near / (near - far), 0]; }

  // Flatten a generator's indexed output into oriented triangles (local space) plus welded outline normals.
  function liveGeo(kind, args, o, flat) {
    var g = MESHES[kind](args, Object.assign({}, o, { flat: flat })), P = [], N = [], HN = [], tris = 0, i;
    var mn = [1e9, 1e9, 1e9], mx = [-1e9, -1e9, -1e9];
    for (i = 0; i < g.t.length; i += 3) {
      var a = g.t[i], b = g.t[i + 1], c = g.t[i + 2], pa = [g.p[a * 3], g.p[a * 3 + 1], g.p[a * 3 + 2]], pb = [g.p[b * 3], g.p[b * 3 + 1], g.p[b * 3 + 2]], pc = [g.p[c * 3], g.p[c * 3 + 1], g.p[c * 3 + 2]];
      var fn = cross([pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]], [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]]), len = Math.sqrt(dot(fn, fn)); if (len < 1e-9) continue;
      var na = [g.n[a * 3], g.n[a * 3 + 1], g.n[a * 3 + 2]], nb = [g.n[b * 3], g.n[b * 3 + 1], g.n[b * 3 + 2]], nc = [g.n[c * 3], g.n[c * 3 + 1], g.n[c * 3 + 2]];
      var avg = [na[0] + nb[0] + nc[0], na[1] + nb[1] + nc[1], na[2] + nb[2] + nc[2]], bad = dot(fn, avg) < 0, fnn = [fn[0] / len, fn[1] / len, fn[2] / len];
      if (bad) fnn = [-fnn[0], -fnn[1], -fnn[2]];
      var vs = bad ? [[pa, na], [pc, nc], [pb, nb]] : [[pa, na], [pb, nb], [pc, nc]];
      vs.forEach(function (v) { var nn = flat ? fnn : v[1]; P.push(v[0][0], v[0][1], v[0][2]); N.push(nn[0], nn[1], nn[2]); for (var k = 0; k < 3; k++) { if (v[0][k] < mn[k]) mn[k] = v[0][k]; if (v[0][k] > mx[k]) mx[k] = v[0][k]; } });
      tris++;
    }
    var map = {}, n = P.length / 3, key;
    for (i = 0; i < n; i++) { key = Math.round(P[i * 3] * 2000) + "," + Math.round(P[i * 3 + 1] * 2000) + "," + Math.round(P[i * 3 + 2] * 2000); var e = map[key] || (map[key] = [0, 0, 0]); e[0] += N[i * 3]; e[1] += N[i * 3 + 1]; e[2] += N[i * 3 + 2]; }
    for (i = 0; i < n; i++) { key = Math.round(P[i * 3] * 2000) + "," + Math.round(P[i * 3 + 1] * 2000) + "," + Math.round(P[i * 3 + 2] * 2000); var h = norm3(map[key]); HN.push(h[0], h[1], h[2]); }
    return { P: new Float32Array(P), N: new Float32Array(N), HN: new Float32Array(HN), n: n, tris: tris, min: mn, max: mx };
  }

  function World(canvas, opts) {
    opts = opts || {}; var self = this;
    this.canvas = canvas; this.palette = opts.palette || {}; this.root = new Node({});
    this.camera = { pos: [0, 6, 10], target: [0, 0, 0], fov: 55, near: 0.1, far: 300 };
    this.light = { dir: [-0.45, 0.8, 0.4] }; this.fog = opts.fog || null; this.bg = opts.background || null;
    this.outlinePx = opts.outline == null ? 1.6 : opts.outline; this.maxDpr = opts.maxDpr || 2; this.stats = { draws: 0, tris: 0, frames: 0, fps: 0 };
    this.gl = canvas.getContext("webgl", { alpha: true, antialias: opts.antialias !== false, premultipliedAlpha: false, preserveDrawingBuffer: !!opts.preserve });
    if (!this.gl) throw new Error("WebGL is not available on this device");
    var gl = this.gl;
    function sh(type, src) { var s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error("shader: " + gl.getShaderInfoLog(s)); return s; }
    var pr = this.pr = gl.createProgram(); gl.attachShader(pr, sh(gl.VERTEX_SHADER, LVS)); gl.attachShader(pr, sh(gl.FRAGMENT_SHADER, LFS)); gl.linkProgram(pr);
    if (!gl.getProgramParameter(pr, gl.LINK_STATUS)) throw new Error("link: " + gl.getProgramInfoLog(pr));
    gl.useProgram(pr); this.U = {}; ["uVP", "uM", "uNM", "uHull", "uOW", "uAsp", "uL", "uCam", "uCol", "uME", "uAlpha", "uUnlit", "uOC", "uFogC", "uFog", "uBlob"].forEach(function (n) { self.U[n] = gl.getUniformLocation(pr, n); });
    this.A = { aP: gl.getAttribLocation(pr, "aP"), aN: gl.getAttribLocation(pr, "aN"), aH: gl.getAttribLocation(pr, "aH") };
    gl.enableVertexAttribArray(this.A.aP); gl.enableVertexAttribArray(this.A.aN); gl.enableVertexAttribArray(this.A.aH);
    this.cache = {}; this.t0 = 0;
    ["box", "sphere", "cyl", "cone", "capsule", "torus", "prism", "wedge", "lathe", "group", "limb"].forEach(function (k) { self[k] = function () { return self.root[k].apply(self.root, arguments); }; });
    this.color = function (c) { return self.resolve(c); }; this.shade = function (c, a) { return shadeC(self.resolve(c), a); }; this.mix = function (a, b, t) { return mixC(self.resolve(a), self.resolve(b), t); };
    this.resize();
  }
  World.prototype.resolve = Scene.prototype.resolve;
  World.prototype.resize = function () {
    var dpr = Math.min(window.devicePixelRatio || 1, this.maxDpr), w = Math.max(1, Math.floor((this.canvas.clientWidth || this.canvas.width) * dpr)), h = Math.max(1, Math.floor((this.canvas.clientHeight || this.canvas.height) * dpr));
    this.dpr = dpr; if (this.canvas.width !== w || this.canvas.height !== h) { this.canvas.width = w; this.canvas.height = h; } this.gl.viewport(0, 0, w, h);
  };
  World.prototype.blob = function (r, opts) { opts = opts || {}; return this.root.cyl(r, r, 0.002, { unlit: true, alpha: opts.alpha == null ? 0.3 : opts.alpha, blob: r, color: opts.color || "#1a1f33", seg: 20, noOutline: true, pos: opts.pos || [0, 0.03, 0] }); };
  World.prototype.geoFor = function (node) {
    var d = node.geo, o = node.o || {}, flat = !!o.flat, key = d.kind + "|" + JSON.stringify(d.args) + "|" + (o.seg || "") + "|" + (flat ? 1 : 0) + "|" + (o.hard ? 1 : 0) + "|" + (o.tube || "");
    var c = this.cache[key]; if (c) return c;
    var g = liveGeo(d.kind, d.args, o, flat), gl = this.gl;
    function buf(arr) { var b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b); gl.bufferData(gl.ARRAY_BUFFER, arr, gl.STATIC_DRAW); return b; }
    c = this.cache[key] = { bp: buf(g.P), bn: buf(g.N), bh: buf(g.HN), n: g.n, tris: g.tris, min: g.min, max: g.max };
    return c;
  };
  World.prototype.worldMatrix = function (node) { var chain = [], n = node; while (n) { chain.unshift(n); n = n.parent; } var m = mIdent(); chain.forEach(function (c) { m = mMul(m, nodeM(c)); }); return m; };
  function nodeM(node) { var o = node.o || {}, sc = o.scale == null ? [1, 1, 1] : (typeof o.scale === "number" ? [o.scale, o.scale, o.scale] : o.scale); return mTRS(o.pos || [0, 0, 0], o.rot || [0, 0, 0], sc); }
  World.prototype.aabb = function (node) {
    var self = this, mn = [1e9, 1e9, 1e9], mx = [-1e9, -1e9, -1e9], found = false, base = node.parent ? this.worldMatrix(node.parent) : mIdent();
    (function walk(n, pm) {
      if (n.o && n.o.hidden) return; var m = mMul(pm, nodeM(n));
      if (n.geo && !(n.o && n.o.unlit && n.o.blob)) { var g = self.geoFor(n); for (var i = 0; i < 8; i++) { var p = xf(m, i & 1 ? g.max[0] : g.min[0], i & 2 ? g.max[1] : g.min[1], i & 4 ? g.max[2] : g.min[2]); for (var k = 0; k < 3; k++) { if (p[k] < mn[k]) mn[k] = p[k]; if (p[k] > mx[k]) mx[k] = p[k]; } found = true; } }
      n.kids.forEach(function (c) { walk(c, m); });
    })(node, base);
    return found ? { min: mn, max: mx } : null;
  };
  // true when the boxes of a and b overlap. shrink (0..0.5) forgives glancing contact.
  World.prototype.hit = function (a, b, shrink) {
    var A = this.aabb(a), B = this.aabb(b); if (!A || !B) return false; var s = shrink || 0;
    for (var k = 0; k < 3; k++) { var pa = (A.max[k] - A.min[k]) * s, pb = (B.max[k] - B.min[k]) * s; if (A.max[k] - pa < B.min[k] + pb || B.max[k] - pb < A.min[k] + pa) return false; }
    return true;
  };
  World.prototype.basis = function () { var c = this.camera, lm = lookAtM(c.pos, c.target); return lm; };
  // screen point (CSS px inside the canvas) to the point on the ground plane y = height. Returns [x, z] or null.
  World.prototype.ground = function (px, py, height) {
    var c = this.camera, lm = this.basis(), W = this.canvas.clientWidth || this.canvas.width, H = this.canvas.clientHeight || this.canvas.height, nx = px / W * 2 - 1, ny = 1 - py / H * 2, th = Math.tan(c.fov * D2R / 2), asp = W / H;
    var d = [lm.f[0] + lm.r[0] * nx * th * asp + lm.u[0] * ny * th, lm.f[1] + lm.r[1] * nx * th * asp + lm.u[1] * ny * th, lm.f[2] + lm.r[2] * nx * th * asp + lm.u[2] * ny * th], h = height || 0;
    if (Math.abs(d[1]) < 1e-6) return null; var t = (h - c.pos[1]) / d[1]; if (t <= 0) return null;
    return [c.pos[0] + d[0] * t, c.pos[2] + d[2] * t];
  };
  // world point to screen CSS px (for labels and HUD). Returns [x, y, visible].
  World.prototype.project = function (p) {
    var c = this.camera, lm = this.basis(), W = this.canvas.clientWidth || this.canvas.width, H = this.canvas.clientHeight || this.canvas.height, d = [p[0] - c.pos[0], p[1] - c.pos[1], p[2] - c.pos[2]];
    var x = dot(d, lm.r), y = dot(d, lm.u), z = dot(d, lm.f), th = Math.tan(c.fov * D2R / 2), asp = W / H; if (z <= 0.01) return [0, 0, false];
    return [(x / (z * th * asp) + 1) / 2 * W, (1 - y / (z * th)) / 2 * H, true];
  };
  World.prototype.render = function () {
    var gl = this.gl, U = this.U, c = this.camera, self = this; this.resize();
    var W = this.canvas.width, H = this.canvas.height, asp = W / H, lm = lookAtM(c.pos, c.target), VP = mMul(perspM(c.fov, asp, c.near, c.far), lm.m);
    var bg = this.bg ? parseHex(this.resolve(this.bg)).map(function (v) { return v / 255; }) : null;
    gl.clearColor(bg ? bg[0] : 0, bg ? bg[1] : 0, bg ? bg[2] : 0, bg ? 1 : 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT); gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL); gl.enable(gl.CULL_FACE); gl.disable(gl.BLEND);
    gl.uniformMatrix4fv(U.uVP, false, new Float32Array(VP)); gl.uniform3fv(U.uL, new Float32Array(norm3(this.light.dir))); gl.uniform3fv(U.uCam, new Float32Array(c.pos)); gl.uniform1f(U.uAsp, asp);
    var fc = this.fog ? parseHex(this.resolve(this.fog.color)).map(function (v) { return v / 255; }) : [0, 0, 0], fn = this.fog ? [this.fog.near, this.fog.far] : [1e6, 2e6];
    gl.uniform3fv(U.uFogC, new Float32Array(fc)); gl.uniform2fv(U.uFog, new Float32Array(fn));
    var oc = parseHex(this.resolve(this.palette.ink || "#222222")).map(function (v) { return v / 255; }); gl.uniform3fv(U.uOC, new Float32Array(oc)); gl.uniform1f(U.uOW, this.outlinePx * this.dpr * 2 / H);
    var opaque = [], clear = [], draws = 0, tris = 0;
    (function walk(n, pm, inh) {
      if (n.o && n.o.hidden) return; var o = n.o || {}, m = mMul(pm, nodeM(n)), ih = { color: o.color || inh.color, shine: o.shine != null ? o.shine : inh.shine, emissive: o.emissive != null ? o.emissive : inh.emissive };
      if (n.geo) { var it = { n: n, m: m, g: self.geoFor(n), col: parseHex(self.resolve(ih.color || "c1")).map(function (v) { return v / 255; }), shine: ih.shine == null ? 0.15 : ih.shine, emis: ih.emissive || 0 }; (o.unlit && o.alpha != null && o.alpha < 1 ? clear : opaque).push(it); }
      n.kids.forEach(function (k) { walk(k, m, ih); });
    })(this.root, mIdent(), { color: "c1", shine: 0.15, emissive: 0 });
    function setM(it) {
      var m = it.m, a = m[0], b = m[4], cc = m[8], d = m[1], e = m[5], f = m[9], g = m[2], h = m[6], i = m[10], C0 = e * i - f * h, C1 = f * g - d * i, C2 = d * h - e * g, det = a * C0 + b * C1 + cc * C2, sg = det < 0 ? -1 : 1;
      gl.uniformMatrix4fv(U.uM, false, new Float32Array(m));
      gl.uniformMatrix3fv(U.uNM, false, new Float32Array([sg * C0, sg * (cc * h - b * i), sg * (b * f - cc * e), sg * C1, sg * (a * i - cc * g), sg * (cc * d - a * f), sg * C2, sg * (b * g - a * h), sg * (a * e - b * d)]));
      return det < 0;
    }
    function bind(g) { gl.bindBuffer(gl.ARRAY_BUFFER, g.bp); gl.vertexAttribPointer(self.A.aP, 3, gl.FLOAT, false, 0, 0); gl.bindBuffer(gl.ARRAY_BUFFER, g.bn); gl.vertexAttribPointer(self.A.aN, 3, gl.FLOAT, false, 0, 0); gl.bindBuffer(gl.ARRAY_BUFFER, g.bh); gl.vertexAttribPointer(self.A.aH, 3, gl.FLOAT, false, 0, 0); }
    if (this.outlinePx > 0) {
      gl.uniform1f(U.uHull, 1);
      opaque.forEach(function (it) { if (it.n.o.noOutline || it.n.o.unlit) return; var mir = setM(it); gl.cullFace(mir ? gl.BACK : gl.FRONT); bind(it.g); gl.drawArrays(gl.TRIANGLES, 0, it.g.n); draws++; });
    }
    gl.uniform1f(U.uHull, 0); gl.uniform1f(U.uAlpha, 1); gl.uniform1f(U.uBlob, 0);
    opaque.forEach(function (it) { var o = it.n.o, mir = setM(it); gl.cullFace(mir ? gl.FRONT : gl.BACK); gl.uniform3fv(U.uCol, new Float32Array(it.col)); gl.uniform2f(U.uME, it.shine, it.emis); gl.uniform1f(U.uUnlit, o.unlit ? 1 : 0); bind(it.g); gl.drawArrays(gl.TRIANGLES, 0, it.g.n); draws++; tris += it.g.tris; });
    if (clear.length) {
      gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false); gl.disable(gl.CULL_FACE); gl.uniform1f(U.uUnlit, 1);
      clear.forEach(function (it) { var o = it.n.o; setM(it); gl.uniform3fv(U.uCol, new Float32Array(it.col)); gl.uniform1f(U.uAlpha, o.alpha); gl.uniform1f(U.uBlob, o.blob || 0); bind(it.g); gl.drawArrays(gl.TRIANGLES, 0, it.g.n); draws++; });
      gl.depthMask(true); gl.disable(gl.BLEND);
    }
    this.stats.draws = draws; this.stats.tris = tris; this.stats.frames++;
  };
  // Fixed-cost game loop: calls update(dt, time) then render. dt is capped at 50ms. Pauses while the tab is hidden.
  World.prototype.loop = function (update) {
    var self = this, last = performance.now(), t = 0, stopped = false, acc = 0, n = 0;
    function f(now) {
      if (stopped) return; var dt = Math.min(0.05, Math.max(0, (now - last) / 1000)); last = now;
      if (!document.hidden) { t += dt; try { update(dt, t); } catch (e) { stopped = true; throw e; } self.render(); acc += dt; n++; if (acc >= 1) { self.stats.fps = Math.round(n / acc); acc = 0; n = 0; } }
      requestAnimationFrame(f);
    }
    requestAnimationFrame(f); return { stop: function () { stopped = true; } };
  };
  World.prototype.dispose = function () { var gl = this.gl; Object.keys(this.cache).forEach(function (k) { var c = this.cache[k]; gl.deleteBuffer(c.bp); gl.deleteBuffer(c.bn); gl.deleteBuffer(c.bh); }, this); this.cache = {}; };

  root.Sailor3D = { run: run, Scene: Scene, World: World, Node: Node, VIEWS: Object.keys(VIEWS), shade: shadeC, mix: mixC, MAX_TRIS: MAX_TRIS };
})(typeof self !== "undefined" ? self : this);
