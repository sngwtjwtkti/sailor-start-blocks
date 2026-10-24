/* Sailor Studio v1: the warm stylized 3D mobile-game chassis (tycoon, adventure, farm, hotel, ranch, shop, arcade).
   Built on three.js (global THREE, inlined before this file). Every game that uses Studio gets, for free:
   filmic lighting with soft sun shadows, painted sky and ground, an art-directed prop kit, rounded animated
   characters and animals, a spring-follow 45 degree camera, a floating joystick, glowing action pads with
   progress and breadcrumb trails, world-space status bubbles, a polished HUD and coin-fly rewards.
   The game only places things and writes rules. No network, no model calls. */
(function (root) {
  "use strict";
  var T = root.THREE;
  if (!T) { root.Studio = null; return; }
  var TAU = Math.PI * 2, D2R = Math.PI / 180;

  /* ---------- small utils ---------- */
  function rng(seed) { var s = (seed >>> 0) || 1; return function () { s ^= s << 13; s ^= s >>> 17; s ^= s << 5; return ((s >>> 0) % 100000) / 100000; }; }
  function col(c) { return new T.Color(c); }
  function damp(a, b, k, dt) { return b + (a - b) * Math.exp(-k * dt); }
  function el(tag, cls, html) { var e = document.createElement(tag); if (cls) e.className = cls; if (html != null) e.innerHTML = html; return e; }
  var MATS = {};
  function mat(color, o) {
    o = o || {};
    var key = color + "|" + (o.rough == null ? 0.82 : o.rough) + "|" + (o.metal || 0) + "|" + (o.emissive || "") + "|" + (o.map ? o.map.uuid : "") + "|" + (o.opacity == null ? 1 : o.opacity);
    if (MATS[key]) return MATS[key];
    var m = new T.MeshStandardMaterial({ color: col(color), roughness: o.rough == null ? 0.82 : o.rough, metalness: o.metal || 0, map: o.map || null, flatShading: !!o.flat });
    if (o.emissive) { m.emissive = col(o.emissive); m.emissiveIntensity = o.glow == null ? 1 : o.glow; }
    if (o.opacity != null && o.opacity < 1) { m.transparent = true; m.opacity = o.opacity; m.depthWrite = false; }
    return (MATS[key] = m);
  }
  var GEOS = {};
  function geo(key, make) { return GEOS[key] || (GEOS[key] = make()); }
  function mesh(g, m, x, y, z, shadow) {
    var me = new T.Mesh(g, m); me.position.set(x || 0, y || 0, z || 0);
    me.castShadow = shadow !== false; me.receiveShadow = true; return me;
  }
  function rbox(w, h, d, r) { // rounded box: soft stylized edges read as "toy quality" under the sun
    return geo("rb" + [w, h, d, r], function () {
      r = Math.min(r == null ? 0.06 : r, w / 2, h / 2, d / 2);
      var s = new T.Shape(), x = -w / 2 + r, y = -h / 2 + r, iw = w - 2 * r, ih = h - 2 * r;
      s.absarc(x, y, r, Math.PI, 1.5 * Math.PI); s.absarc(x + iw, y, r, 1.5 * Math.PI, TAU); s.absarc(x + iw, y + ih, r, 0, Math.PI / 2); s.absarc(x, y + ih, r, Math.PI / 2, Math.PI);
      var g = new T.ExtrudeGeometry(s, { depth: Math.max(0.001, d - 2 * r), bevelEnabled: true, bevelSize: r, bevelThickness: r, bevelSegments: 2, curveSegments: 3 });
      g.translate(0, 0, -(d - 2 * r) / 2); g.computeVertexNormals(); return g;
    });
  }
  function sph(r, ws, hs) { return geo("s" + r + ws, function () { return new T.SphereGeometry(r, ws || 18, hs || 12); }); }
  function cyl(rt, rb, h, s) { return geo("c" + [rt, rb, h, s], function () { return new T.CylinderGeometry(rt, rb, h, s || 14); }); }
  function cap(r, l) { return geo("k" + r + "_" + l, function () { return new T.CapsuleGeometry(r, l, 6, 14); }); }
  function cone(r, h, s) { return geo("o" + [r, h, s], function () { return new T.ConeGeometry(r, h, s || 12); }); }

  /* ---------- painted textures (canvas, generated once) ---------- */
  function canvasTex(w, h, paint, repeat) {
    var c = document.createElement("canvas"); c.width = w; c.height = h; paint(c.getContext("2d"), w, h);
    var t = new T.CanvasTexture(c); t.colorSpace = T.SRGBColorSpace; t.anisotropy = 4;
    if (repeat) { t.wrapS = t.wrapT = T.RepeatWrapping; t.repeat.set(repeat[0], repeat[1]); }
    t.__canvas = c; return t;
  }
  var TEX = {};
  function woodTex() {
    return TEX.wood || (TEX.wood = canvasTex(256, 256, function (g, w, h) {
      var r = rng(7); g.fillStyle = "#c08a55"; g.fillRect(0, 0, w, h);
      for (var i = 0; i < 8; i++) { g.fillStyle = i % 2 ? "rgba(120,70,30,.10)" : "rgba(255,220,170,.08)"; g.fillRect(0, i * 32, w, 32); g.fillStyle = "rgba(70,40,15,.45)"; g.fillRect(0, i * 32, w, 2); }
      for (var k = 0; k < 140; k++) { g.strokeStyle = "rgba(90,50,20," + (0.08 + r() * 0.12) + ")"; g.lineWidth = 1; var y = r() * h; g.beginPath(); g.moveTo(0, y); g.bezierCurveTo(w * .3, y + r() * 6 - 3, w * .7, y + r() * 6 - 3, w, y + r() * 4 - 2); g.stroke(); }
    }));
  }
  function roofTex() {
    return TEX.roof || (TEX.roof = canvasTex(256, 256, function (g, w, h) {
      g.fillStyle = "#8a4a32"; g.fillRect(0, 0, w, h); var r = rng(3);
      for (var y = 0; y < 8; y++) for (var x = 0; x < 8; x++) { var o = (y % 2) * 16; g.fillStyle = "rgba(" + (150 + r() * 40 | 0) + "," + (70 + r() * 30 | 0) + ",45,1)"; g.fillRect(x * 32 + o - 15, y * 32, 30, 28); g.fillStyle = "rgba(40,15,5,.35)"; g.fillRect(x * 32 + o - 15, y * 32 + 26, 30, 3); }
    }));
  }

  /* ---------- World ---------- */
  var LOOKS = {
    sunny: { skyTop: "#5fb4f0", skyHorizon: "#d8eefa", sun: "#fff3dc", sunI: 3.1, hemiSky: "#cfe8ff", hemiGround: "#8a7a4a", hemiI: 1.25, fog: "#cfe6f2", exposure: 1.05 },
    golden: { skyTop: "#6aa8e0", skyHorizon: "#ffe2b8", sun: "#ffd9a0", sunI: 3.2, hemiSky: "#ffe8cc", hemiGround: "#7a6038", hemiI: 1.15, fog: "#f3dcc0", exposure: 1.08 },
    dusk: { skyTop: "#3b4f8f", skyHorizon: "#f6a57a", sun: "#ffb480", sunI: 2.4, hemiSky: "#a7a8d8", hemiGround: "#4a3a3a", hemiI: 1.0, fog: "#d79a88", exposure: 1.1 },
    snow: { skyTop: "#7cb6e6", skyHorizon: "#eef6fb", sun: "#ffffff", sunI: 2.8, hemiSky: "#e6f2ff", hemiGround: "#b0b8c8", hemiI: 1.4, fog: "#e4eef6", exposure: 1.0 },
    // cinematic moods
    warm: { skyTop: "#5aa6e8", skyHorizon: "#ffe6c4", sun: "#ffe2b0", sunI: 3.3, hemiSky: "#ffe9d2", hemiGround: "#8a6a40", hemiI: 1.2, fog: "#f2e0c6", exposure: 1.12 },
    daylight: { skyTop: "#4f9fe6", skyHorizon: "#e2f0fb", sun: "#ffffff", sunI: 3.0, hemiSky: "#dcecff", hemiGround: "#7d8a60", hemiI: 1.3, fog: "#d8e8f4", exposure: 1.05 },
    sunset: { skyTop: "#2f3f7a", skyHorizon: "#ff9a5a", sun: "#ffa060", sunI: 2.9, hemiSky: "#c09ad0", hemiGround: "#4a2e2a", hemiI: 0.9, fog: "#e08a70", exposure: 1.18, sunOffset: [-30, 12, 14] },
    dungeon: { skyTop: "#0c0e1c", skyHorizon: "#2a2440", sun: "#ffb46a", sunI: 2.2, hemiSky: "#5a5aa0", hemiGround: "#1a1420", hemiI: 0.55, fog: "#1a1828", exposure: 1.25, fogNear: 18, fogFar: 70 },
    neon: { skyTop: "#08061a", skyHorizon: "#3a1050", sun: "#9ae6ff", sunI: 1.8, hemiSky: "#ff4fd8", hemiGround: "#1030a0", hemiI: 0.9, fog: "#1c0a30", exposure: 1.2, fogNear: 25, fogFar: 95, rim: "#ff3fd0" }
  };
  var GROUNDS = {
    meadow: { base: "#7fbf4d", dark: "#5a9a36", light: "#a6d65f", path: "#d9b583", pathDark: "#b8905e", tuft: ["#5f9f35", "#79b944", "#94cc55"] },
    sand: { base: "#e9cf98", dark: "#d4b47a", light: "#f6e2b4", path: "#c9a36d", pathDark: "#a8834f", tuft: ["#9fb35a", "#b9c46a", "#c8b46a"] },
    snow: { base: "#f2f6fa", dark: "#d8e2ec", light: "#ffffff", path: "#c9d3dd", pathDark: "#a9b6c4", tuft: ["#dfe8f0", "#c9d7e3", "#ffffff"] },
    city: { base: "#9aa3a8", dark: "#858d92", light: "#b4bcc0", path: "#cfc8b8", pathDark: "#aaa290", tuft: ["#6f9f45", "#82b452", "#5e8f3a"] }
  };

  function World(stage, opt) {
    if (!(this instanceof World)) return new World(stage, opt);
    opt = opt || {};
    var self = this; this.stage = stage; this.look = LOOKS[opt.mood] || LOOKS[opt.look] || LOOKS.sunny; this.groundStyle = GROUNDS[opt.ground] || GROUNDS.meadow;
    if (!opt.fogNear && this.look.fogNear) opt.fogNear = this.look.fogNear; if (!opt.fogFar && this.look.fogFar) opt.fogFar = this.look.fogFar;
    this.size = opt.size || 60; this.solids = []; this.pads = []; this.bubbles = []; this.chars = []; this.updaters = []; this.assetModels = []; this.coins = 0;
    if (getComputedStyle(stage).position === "static") stage.style.position = "relative";
    stage.classList.add("st-stage");
    var canvas = el("canvas", "st-canvas"); stage.appendChild(canvas); this.canvas = canvas;
    this.ui = el("div", "st-ui"); stage.appendChild(this.ui);
    this.world = el("div", "st-worldui"); this.ui.appendChild(this.world);
    var r = this.renderer = new T.WebGLRenderer({ canvas: canvas, antialias: true, powerPreference: "high-performance" });
    r.setPixelRatio(Math.min(root.devicePixelRatio || 1, 2));
    r.outputColorSpace = T.SRGBColorSpace; r.toneMapping = T.ACESFilmicToneMapping; r.toneMappingExposure = this.look.exposure;
    r.shadowMap.enabled = true; r.shadowMap.type = T.PCFSoftShadowMap;
    var sc = this.scene = new T.Scene();
    sc.fog = new T.Fog(this.look.fog, opt.fogNear || 45, opt.fogFar || 140);
    this.camera = new T.PerspectiveCamera(opt.fov || 46, 1, 0.3, 260);
    // sky dome: vertical gradient plus a warm sun glow
    var sky = new T.Mesh(new T.SphereGeometry(200, 24, 12), new T.ShaderMaterial({ side: T.BackSide, depthWrite: false, fog: false,
      uniforms: { top: { value: col(this.look.skyTop) }, hor: { value: col(this.look.skyHorizon) }, sunDir: { value: new T.Vector3(0.4, 0.5, -0.8).normalize() } },
      vertexShader: "varying vec3 vP; void main(){ vP = normalize(position); gl_Position = projectionMatrix*modelViewMatrix*vec4(position,1.); }",
      fragmentShader: "uniform vec3 top; uniform vec3 hor; uniform vec3 sunDir; varying vec3 vP; void main(){ float h = clamp(vP.y*1.6,0.,1.); vec3 c = mix(hor, top, pow(h,.7)); float s = max(dot(vP,sunDir),0.); c += vec3(1.,.9,.7)*pow(s,24.)*.45; gl_FragColor = vec4(c,1.); }" }));
    sky.renderOrder = -10; sc.add(sky); this.sky = sky;
    sc.add(this.hemi = new T.HemisphereLight(this.look.hemiSky, this.look.hemiGround, this.look.hemiI));
    var sun = this.sun = new T.DirectionalLight(this.look.sun, this.look.sunI);
    sun.castShadow = true; var low = (root.innerWidth || 400) < 700;
    sun.shadow.mapSize.set(low ? 1024 : 2048, low ? 1024 : 2048);
    var sh = sun.shadow.camera; sh.left = -26; sh.right = 26; sh.top = 26; sh.bottom = -26; sh.near = 1; sh.far = 90;
    sun.shadow.bias = -0.0006; sun.shadow.normalBias = 0.03; sun.shadow.radius = 3;
    sc.add(sun); sc.add(sun.target); this.sunOffset = new T.Vector3(-14, 26, 12);
    // back rim light: separates characters from the background like a lit film set
    this.rim = new T.DirectionalLight("#ffffff", 0); sc.add(this.rim); sc.add(this.rim.target);
    this.setMood(this.look);
    this._ground(opt);
    this.cam = { target: new T.Vector3(0, 0, 0), dist: opt.camDist || 21, pitch: opt.camPitch || 36, yaw: opt.camYaw || 0, lead: opt.camLead == null ? 4.5 : opt.camLead, follow: null, stiff: 5, pos: new T.Vector3() };
    this.stats = { draws: 0, tris: 0, fps: 60 };
    this._resize = function () { var w = stage.clientWidth || 1, h = stage.clientHeight || 1; r.setSize(w, h, false); self.camera.aspect = w / h; self.camera.updateProjectionMatrix(); };
    this._resize(); root.addEventListener("resize", this._resize);
    if (root.ResizeObserver) new ResizeObserver(this._resize).observe(stage);
    this.input = { x: 0, z: 0, active: false };
    this._keys = {};
    root.addEventListener("keydown", function (e) { self._keys[e.key.toLowerCase()] = 1; });
    root.addEventListener("keyup", function (e) { self._keys[e.key.toLowerCase()] = 0; });
    this._snapCamera();
    this._baseFov = opt.fov || 46;
    if (opt.style || opt.polish !== false) this.setStyle(opt.style || "store");
  }
  var W = World.prototype;
  // switch cinematic mood live: world.setMood('warm'|'daylight'|'sunset'|'dungeon'|'neon'|'sunny'|'golden'|'dusk'|'snow')
  W.setMood = function (m) {
    var L = typeof m === "string" ? LOOKS[m] : m; if (!L) return this; this.look = L;
    this.renderer.toneMappingExposure = L.exposure; this.scene.fog.color.set(L.fog);
    if (L.fogNear) this.scene.fog.near = L.fogNear; if (L.fogFar) this.scene.fog.far = L.fogFar;
    this.sky.material.uniforms.top.value.set(L.skyTop); this.sky.material.uniforms.hor.value.set(L.skyHorizon);
    this.hemi.color.set(L.hemiSky); this.hemi.groundColor.set(L.hemiGround); this.hemi.intensity = L.hemiI;
    this.sun.color.set(L.sun); this.sun.intensity = L.sunI; if (L.sunOffset) this.sunOffset.set(L.sunOffset[0], L.sunOffset[1], L.sunOffset[2]);
    if (this.rim) { this.rim.color.set(L.rim || L.hemiSky); this.rim.intensity = L.rim ? 1.6 : 0.7; }
    this.mood = typeof m === "string" ? m : null; return this;
  };
  World.moods = function () { return Object.keys(LOOKS); };

  W._ground = function (opt) {
    var gs = this.groundStyle, S = this.size, self = this;
    this.span = S * 1.4; var span = this.span;
    this.groundTex = canvasTex(2048, 2048, function (g, w, h) {
      var r = rng(11); g.fillStyle = gs.base; g.fillRect(0, 0, w, h);
      for (var i = 0; i < 2200; i++) { var x = r() * w, y = r() * h, rad = 12 + r() * 70; var gr = g.createRadialGradient(x, y, 0, x, y, rad); var c = r() < .5 ? gs.dark : gs.light; gr.addColorStop(0, c); gr.addColorStop(1, "rgba(0,0,0,0)"); g.globalAlpha = .18 + r() * .2; g.fillStyle = gr; g.fillRect(x - rad, y - rad, rad * 2, rad * 2); }
      g.globalAlpha = 1;
    });
    var gm = new T.Mesh(new T.PlaneGeometry(span, span), new T.MeshStandardMaterial({ map: this.groundTex, roughness: 1 }));
    var outer = new T.Mesh(new T.PlaneGeometry(600, 600), new T.MeshStandardMaterial({ color: col(gs.base), roughness: 1 })); outer.rotation.x = -Math.PI / 2; outer.position.y = -.02; outer.receiveShadow = true; this.scene.add(outer);
    gm.rotation.x = -Math.PI / 2; gm.receiveShadow = true; this.scene.add(gm); this.groundMesh = gm;
    this.groundTex.repeat.set(1, 1);
    // tufts of grass everywhere: one instanced draw
    if (opt.tufts !== false) {
      var n = opt.tufts || 1400, r = rng(5), tg = new T.ConeGeometry(0.07, 0.42, 4); tg.translate(0, 0.21, 0);
      var im = new T.InstancedMesh(tg, new T.MeshStandardMaterial({ roughness: 1 }), n), m4 = new T.Matrix4(), q = new T.Quaternion(), e = new T.Euler(), c = new T.Color();
      for (var i = 0; i < n; i++) {
        e.set((r() - .5) * .5, r() * TAU, (r() - .5) * .5); q.setFromEuler(e); var s = .6 + r() * .9;
        m4.compose(new T.Vector3((r() - .5) * S * 1.6, 0, (r() - .5) * S * 1.6), q, new T.Vector3(s, s, s)); im.setMatrixAt(i, m4);
        im.setColorAt(i, c.set(gs.tuft[i % gs.tuft.length]));
      }
      im.receiveShadow = true; this.scene.add(im); this.tufts = im;
    }
  };
  // Paint a soft dirt path onto the ground: points [[x,z],...], width in meters.
  W.path = function (pts, width) {
    var gs = this.groundStyle, S = this.span, c = this.groundTex.__canvas, g = c.getContext("2d"), k = c.width / S;
    function P(p) { return [(p[0] + S / 2) * k, (p[1] + S / 2) * k]; }
    width = (width || 3) * k; g.lineCap = "round"; g.lineJoin = "round";
    [[width * 1.15, gs.pathDark, .5], [width, gs.path, 1], [width * .55, "rgba(255,240,210,.25)", 1]].forEach(function (L) {
      g.globalAlpha = L[2]; g.strokeStyle = L[1]; g.lineWidth = L[0]; g.beginPath(); var a = P(pts[0]); g.moveTo(a[0], a[1]);
      for (var i = 1; i < pts.length; i++) { var b = P(pts[i]); g.lineTo(b[0], b[1]); } g.stroke();
    });
    var r = rng(pts.length * 13); g.globalAlpha = .5;
    for (var i = 0; i < 300; i++) { var s = pts[(r() * pts.length) | 0], q = P([s[0] + (r() - .5) * 3, s[1] + (r() - .5) * 3]); g.fillStyle = r() < .5 ? gs.pathDark : "#f0d8b0"; g.fillRect(q[0], q[1], 2, 2); }
    g.globalAlpha = 1; this.groundTex.needsUpdate = true;
    // keep tufts off paths
    if (this.tufts) { var m4 = new T.Matrix4(), v = new T.Vector3(), z = new T.Matrix4().makeScale(0, 0, 0), hw = width / k / 2;
      for (var t = 0; t < this.tufts.count; t++) { this.tufts.getMatrixAt(t, m4); v.setFromMatrixPosition(m4);
        for (var j = 1; j < pts.length; j++) if (segDist(v.x, v.z, pts[j - 1], pts[j]) < hw) { this.tufts.setMatrixAt(t, z); break; } }
      this.tufts.instanceMatrix.needsUpdate = true; }
    return this;
  };
  function segDist(x, z, a, b) { var dx = b[0] - a[0], dz = b[1] - a[1], l = dx * dx + dz * dz || 1, t = Math.max(0, Math.min(1, ((x - a[0]) * dx + (z - a[1]) * dz) / l)); var px = a[0] + t * dx - x, pz = a[1] + t * dz - z; return Math.sqrt(px * px + pz * pz); }

  // Add any object. o: {pos:[x,y,z] or [x,z], rot: degrees around y, scale, solid:true|radius}
  W.add = function (obj, o) {
    o = o || {}; var p = o.pos || [0, 0, 0]; if (p.length === 2) p = [p[0], 0, p[1]];
    obj.position.set(p[0], p[1], p[2]); if (o.rot) obj.rotation.y = o.rot * D2R; if (o.scale) obj.scale.setScalar(o.scale);
    this.scene.add(obj);
    var self = this; obj.traverse(function (node) { if (node.__studioAsset) { node._assetWorld = self; if (self.assetModels.indexOf(node) < 0) self.assetModels.push(node); } });
    if (o.solid) { obj.updateMatrixWorld(true); var b = new T.Box3().setFromObject(obj); if (typeof o.solid === "number") this.solids.push({ c: true, x: p[0], z: p[2], r: o.solid }); else this.solids.push({ x0: b.min.x, x1: b.max.x, z0: b.min.z, z1: b.max.z }); }
    return obj;
  };
  W.solid = function (x, z, r) { this.solids.push({ c: true, x: x, z: z, r: r }); return this; };
  W.solidBox = function (x0, z0, x1, z1) { this.solids.push({ x0: Math.min(x0, x1), x1: Math.max(x0, x1), z0: Math.min(z0, z1), z1: Math.max(z0, z1) }); return this; };
  W.collide = function (pos, rad) {
    for (var i = 0; i < this.solids.length; i++) {
      var s = this.solids[i];
      if (s.c) { var dx = pos.x - s.x, dz = pos.z - s.z, d = Math.sqrt(dx * dx + dz * dz), m = s.r + rad; if (d < m && d > 1e-4) { pos.x = s.x + dx / d * m; pos.z = s.z + dz / d * m; } }
      else { var cx = Math.max(s.x0, Math.min(pos.x, s.x1)), cz = Math.max(s.z0, Math.min(pos.z, s.z1)), ex = pos.x - cx, ez = pos.z - cz, dd = Math.sqrt(ex * ex + ez * ez);
        if (dd < rad) { if (dd > 1e-4) { pos.x = cx + ex / dd * rad; pos.z = cz + ez / dd * rad; } else { var l = pos.x - s.x0, rr = s.x1 - pos.x, f = pos.z - s.z0, bk = s.z1 - pos.z, mn = Math.min(l, rr, f, bk); if (mn === l) pos.x = s.x0 - rad; else if (mn === rr) pos.x = s.x1 + rad; else if (mn === f) pos.z = s.z0 - rad; else pos.z = s.z1 + rad; } } }
    }
    var lim = this.size / 2 - 1; pos.x = Math.max(-lim, Math.min(lim, pos.x)); pos.z = Math.max(-lim, Math.min(lim, pos.z));
  };

  /* ---------- camera ---------- */
  W.follow = function (obj, o) { o = o || {}; this.cam.follow = obj; if (o.dist) this.cam.dist = o.dist; if (o.pitch) this.cam.pitch = o.pitch; if (o.yaw != null) this.cam.yaw = o.yaw; this._snapCamera(); return this; };
  W._aim = function (out) { var c = this.cam, y = c.yaw * D2R; return out.set(c.target.x - Math.sin(y) * c.lead, c.target.y, c.target.z - Math.cos(y) * c.lead); };
  W._camPos = function (out) { var c = this.cam, p = c.pitch * D2R, y = c.yaw * D2R, a = this._aim(new T.Vector3()); return out.set(a.x + Math.sin(y) * Math.cos(p) * c.dist, a.y + Math.sin(p) * c.dist, a.z + Math.cos(y) * Math.cos(p) * c.dist); };
  W._snapCamera = function () { if (this.cam.follow) { this.cam.target.copy(this.cam.follow.position); this.cam.target.y += .6; } this._camPos(this.cam.pos); this.camera.position.copy(this.cam.pos); this.camera.lookAt(this._aim(new T.Vector3())); };
  // shake(intensity 0..1+, seconds): trauma model, stacks up to 1
  function shakeScale() { var F = root.Feel; return F && F.settings ? (F.settings.reduce ? .3 : (F.settings.shake == null ? 1 : F.settings.shake)) : 1; }
  // punch(deg): brief FOV zoom for boosts/impacts (negative zooms in). kick([x,y,z]): recoil push in world units
  W.punch = function (deg) { this._fovPunch = (this._fovPunch || 0) + (deg == null ? 6 : deg); return this; };
  W.kick = function (v) { this._kick = this._kick || new T.Vector3(); if (v) this._kick.add(v.isVector3 ? v : new T.Vector3(v[0] || 0, v[1] || 0, v[2] || 0)); return this; };
  W.setFov = function (deg) { this._baseFov = deg; return this; };
  W.shake = function (amt, dur) { amt = amt == null ? 0.3 : amt; this._shakeAmp = Math.max(1, amt); this._trauma = Math.min(1, (this._trauma || 0) + Math.min(1, amt)); this._shakeDur = dur || .4; return this; };
  // screen point of a world position (for HUD), [x, y, visible]
  W.project = function (v) { var p = (v.isVector3 ? v.clone() : new T.Vector3(v[0], v[1], v[2])).project(this.camera), w = this.stage.clientWidth, h = this.stage.clientHeight; return [(p.x + 1) / 2 * w, (1 - p.y) / 2 * h, p.z < 1 && p.z > -1]; };

  /* ---------- input: floating joystick + keys ---------- */
  W.joystick = function (o) {
    o = o || {}; var self = this, base = el("div", "st-joy"), knob = el("div", "st-joy-knob");
    base.innerHTML = '<svg viewBox="0 0 100 100"><path d="M50 9l6 8H44zM50 91l-6-8h12zM9 50l8-6v12zM91 50l-8 6V44z"/></svg>'; base.appendChild(knob); this.ui.appendChild(base);
    var R = 46, id = null, ox = 0, oy = 0, home = function () { base.style.left = ""; base.style.top = ""; base.classList.remove("on"); knob.style.transform = ""; };
    this.stage.addEventListener("pointerdown", function (e) {
      if (id !== null || e.target.closest(".st-btn,.st-action,button,.modal")) return;
      id = e.pointerId; var b = self.stage.getBoundingClientRect(); ox = e.clientX; oy = e.clientY;
      base.style.left = (ox - b.left - 65) + "px"; base.style.top = (oy - b.top - 65) + "px"; base.classList.add("on");
      try { self.stage.setPointerCapture(id); } catch (_) {}
    });
    this.stage.addEventListener("pointermove", function (e) {
      if (e.pointerId !== id) return; var dx = e.clientX - ox, dy = e.clientY - oy, d = Math.sqrt(dx * dx + dy * dy), m = Math.min(d, R);
      if (d > 0) { dx = dx / d * m; dy = dy / d * m; } knob.style.transform = "translate(" + dx + "px," + dy + "px)";
      self.input.x = dx / R; self.input.z = dy / R; self.input.active = m > 6;
    });
    function up(e) { if (e.pointerId !== id) return; id = null; self.input.x = self.input.z = 0; self.input.active = false; home(); }
    this.stage.addEventListener("pointerup", up); this.stage.addEventListener("pointercancel", up);
    return this;
  };
  W.move = function () { // camera-relative input vector, joystick or WASD/arrows
    var k = this._keys, x = this.input.x, z = this.input.z;
    if (k.a || k.arrowleft) x = -1; if (k.d || k.arrowright) x = 1; if (k.w || k.arrowup) z = -1; if (k.s || k.arrowdown) z = 1;
    var y = this.cam.yaw * D2R, c = Math.cos(y), s = Math.sin(y), l = Math.sqrt(x * x + z * z); if (l > 1) { x /= l; z /= l; }
    return { x: x * c + z * s, z: -x * s + z * c, amount: Math.min(1, l) };
  };

  /* ---------- characters ---------- */
  var SKIN = ["#f2c6a0", "#e0a982", "#c68863", "#8d5a3b", "#f7d7bd"];
  // A rounded chibi humanoid with procedural walk/idle/work/sit/cheer animation. o: {skin, shirt, pants, shoes, hair, hat:'cowboy'|'cap'|'helmet'|'chef'|'none', vest, scale}
  W.character = function (o) {
    o = o || {}; var g = new T.Group(), skin = o.skin || SKIN[0], s = o.scale || 1;
    var body = new T.Group(); g.add(body); body.position.y = 0.62;
    var torso = mesh(cap(0.27, 0.32), mat(o.shirt || "#d6332e")); torso.position.y = 0.32; torso.scale.set(1, 1, .82); body.add(torso);
    if (o.vest) { var v = mesh(cap(0.285, 0.26), mat(o.vest)); v.position.y = 0.34; v.scale.set(1.0, .95, .86); body.add(v); }
    var belt = mesh(cyl(.272, .272, .07, 16), mat("#5a3a22")); belt.position.y = 0.12; belt.scale.z = .84; body.add(belt);
    var head = new T.Group(); head.position.y = 0.9; body.add(head);
    head.add(mesh(sph(0.3, 22, 16), mat(skin, { rough: .65 })));
    var hairM = mat(o.hair || "#5b3520");
    var hb = mesh(sph(0.31, 18, 12), hairM); hb.scale.set(1, .8, 1); hb.position.set(0, .06, -.05); head.add(hb);
    [-1, 1].forEach(function (sd) { var e = mesh(sph(.045, 10, 8), mat("#2a1a12", { rough: .3 }), sd * .11, .02, .27, false); head.add(e); var w = mesh(sph(.015, 6, 6), mat("#ffffff", { emissive: "#ffffff", glow: .6 }), sd * .11 + .015, .04, .31, false); head.add(w); var ck = mesh(sph(.05, 8, 6), mat("#ff8a80", { opacity: .55 }), sd * .17, -.06, .24, false); head.add(ck); });
    var hat = o.hat || "none", hatM = mat(o.hatColor || (hat === "cowboy" ? "#e2b45c" : hat === "helmet" ? "#1d1d24" : hat === "chef" ? "#ffffff" : "#2f6bd8"));
    if (hat === "cowboy") { var brim = mesh(cyl(.52, .55, .05, 24), hatM, 0, .2, 0); brim.rotation.x = -.12; head.add(brim); var crown = mesh(cap(.24, .14), hatM, 0, .34, -.01); crown.scale.set(1, .8, .9); head.add(crown); head.add(mesh(cyl(.245, .245, .06, 20), mat("#7a4a26"), 0, .25, -.01)); }
    else if (hat === "cap") { var cp = mesh(sph(.32, 18, 10), hatM, 0, .1, -.02); cp.scale.set(1, .65, 1); head.add(cp); var bill = mesh(cyl(.2, .2, .04, 16), hatM, 0, .1, .28); bill.scale.z = .6; head.add(bill); }
    else if (hat === "helmet") { var hm = mesh(sph(.34, 20, 12), hatM, 0, .07, -.02); hm.scale.set(1, .85, 1); head.add(hm); }
    else if (hat === "chef") { head.add(mesh(cyl(.25, .22, .3, 18), hatM, 0, .38, 0)); head.add(mesh(sph(.27, 16, 10), hatM, 0, .55, 0)); }
    function limb(r, l, m) { var p = new T.Group(), me = mesh(cap(r, l), m); me.position.y = -l / 2 - r * .6; p.add(me); p.seg = me; return p; }
    var armM = mat(o.sleeves || o.shirt || "#d6332e"), handM = mat(skin, { rough: .65 });
    var aL = limb(.085, .3, armM), aR = limb(.085, .3, armM); aL.position.set(-.33, .55, 0); aR.position.set(.33, .55, 0); body.add(aL); body.add(aR);
    [aL, aR].forEach(function (a) { a.add(mesh(sph(.09, 10, 8), handM, 0, -.52, 0)); });
    var legM = mat(o.pants || "#33508f"), shoeM = mat(o.shoes || "#6b3f22");
    var lL = limb(.1, .28, legM), lR = limb(.1, .28, legM); lL.position.set(-.13, 0.02, 0); lR.position.set(.13, 0.02, 0); body.add(lL); body.add(lR);
    [lL, lR].forEach(function (l) { var sh = mesh(rbox(.2, .13, .3, .06), shoeM, 0, -.5, .04); l.add(sh); });
    g.scale.setScalar(s);
    var ch = { node: g, body: body, head: head, arms: [aL, aR], legs: [lL, lR], radius: .4 * s, speed: 0, pose: "auto", phase: Math.random() * 6, last: new T.Vector3(), position: g.position, rider: false, kind: "human" };
    ch.say = null; this.chars.push(ch); return ch;
  };
  // Quadruped horse/pony/cow/dog with gait animation. o: {coat, mane, hooves, socks, kind:'horse'|'pony'|'cow'|'dog', saddle}
  W.horse = function (o) {
    o = o || {}; var g = new T.Group(), coat = mat(o.coat || "#a0592d", { rough: .6 }), mane = mat(o.mane || "#3a2214", { rough: .7 }), sc = o.kind === "pony" ? .8 : o.kind === "dog" ? .45 : 1;
    var body = new T.Group(); body.position.y = 1.15; g.add(body);
    var torso = mesh(cap(.42, .95), coat); torso.rotation.x = Math.PI / 2; body.add(torso);
    var chest = mesh(sph(.44, 18, 12), coat, 0, .04, .55); body.add(chest);
    var neck = new T.Group(); neck.position.set(0, .2, .72); body.add(neck);
    var nk = mesh(cap(.22, .55), coat, 0, .32, .1); nk.rotation.x = .55; neck.add(nk);
    var head = new T.Group(); head.position.set(0, .72, .32); neck.add(head);
    var hd = mesh(cap(.17, .38), coat, 0, -.05, .18); hd.rotation.x = 1.25; head.add(hd);
    head.add(mesh(sph(.16, 14, 10), mat(o.muzzle || "#5a3220", { rough: .5 }), 0, -.16, .4));
    [-1, 1].forEach(function (sd) { var e = mesh(cone(.07, .2, 6), coat, sd * .1, .18, .02); e.rotation.z = -sd * .25; head.add(e); head.add(mesh(sph(.04, 8, 6), mat("#1a0f0a", { rough: .25 }), sd * .15, .02, .2, false)); });
    if (o.blaze !== false) { var bl = mesh(cap(.05, .25), mat("#f4ead8"), 0, .02, .33, false); bl.rotation.x = 1.25; head.add(bl); }
    for (var i = 0; i < 5; i++) { var m = mesh(rbox(.08, .2, .16, .03), mane, 0, .48 - i * .02, -.05 + i * .12); m.rotation.x = .55; neck.add(m); m.position.set(0, .2 + i * .12, -.08 + i * .07); }
    var tail = new T.Group(); tail.position.set(0, .15, -.88); body.add(tail);
    var tl = mesh(cap(.11, .6), mane, 0, -.38, -.12); tl.rotation.x = .35; tail.add(tl);
    var legs = [], sock = mat(o.socks || o.coat || "#a0592d"), hoof = mat(o.hooves || "#3a2a20", { rough: .5 });
    [[-.24, .55], [.24, .55], [-.24, -.55], [.24, -.55]].forEach(function (p, k) {
      var up = new T.Group(); up.position.set(p[0], -.15, p[1]); body.add(up);
      var th = mesh(cap(.13, .35), coat, 0, -.3, 0); up.add(th);
      var low = new T.Group(); low.position.y = -.55; up.add(low);
      low.add(mesh(cap(.08, .28), k % 3 === 0 ? sock : coat, 0, -.2, 0)); low.add(mesh(cyl(.1, .11, .1, 10), hoof, 0, -.4, 0));
      legs.push({ up: up, low: low, front: p[1] > 0, side: p[0] > 0 ? 1 : -1 });
    });
    var saddle = null;
    if (o.saddle !== false) { saddle = new T.Group(); saddle.position.set(0, .42, -.05); body.add(saddle); var sd = mesh(rbox(.62, .12, .7, .05), mat(o.saddle || "#6b3a1e", { rough: .5 })); saddle.add(sd); saddle.add(mesh(rbox(.66, .03, .8, .015), mat(o.blanket || "#f2efe6"), 0, -.06, 0)); }
    g.scale.setScalar(sc);
    var h = { node: g, body: body, neck: neck, head: head, tail: tail, legs: legs, saddle: saddle, radius: .7 * sc, speed: 0, phase: Math.random() * 6, last: new T.Vector3(), position: g.position, kind: "animal", rider: null };
    h.mount = function (c) { if (!saddle) return; h.rider = c; c.rider = true; saddle.add(c.node); c.node.position.set(0, -.25, -.05); c.node.rotation.set(0, 0, 0); c.node.scale.setScalar(1 / sc); };
    this.chars.push(h); return h;
  };
  // Move a character toward [x,z]; returns true on arrival. Animation follows automatically from movement.
  W.walkTo = function (c, to, speed, dt) {
    var dx = to[0] - c.position.x, dz = to[1] - c.position.z, d = Math.sqrt(dx * dx + dz * dz), st = (speed || 3) * dt;
    if (d < 0.05) return true; c.position.x += dx / d * Math.min(st, d); c.position.z += dz / d * Math.min(st, d);
    c.node.rotation.y = damp(c.node.rotation.y, angleNear(c.node.rotation.y, Math.atan2(dx, dz)), 12, dt); return d <= st;
  };
  function angleNear(cur, t) { while (t - cur > Math.PI) t -= TAU; while (t - cur < -Math.PI) t += TAU; return t; }
  W._animate = function (dt, t) {
    for (var i = 0; i < this.chars.length; i++) {
      var c = this.chars[i]; if (!c.node.parent) continue;
      var dx = c.position.x - c.last.x, dz = c.position.z - c.last.z, sp = dt > 0 ? Math.sqrt(dx * dx + dz * dz) / dt : 0; c.last.copy(c.position);
      c.speed = damp(c.speed, Math.min(sp, 12), 10, dt);
      var run = Math.min(1, c.speed / 3.5);
      if (c.kind === "human") {
        c.phase += dt * (4 + c.speed * 2.4); var sw = Math.sin(c.phase), pose = c.pose;
        if (c.rider) { c.legs[0].rotation.set(-1.3, 0, -.5); c.legs[1].rotation.set(-1.3, 0, .5); c.arms[0].rotation.set(-.9, 0, .1); c.arms[1].rotation.set(-.9, 0, -.1); c.body.position.y = .62; continue; }
        if (pose === "cheer") { c.arms[0].rotation.set(0, 0, -2.6 - Math.sin(t * 12) * .3); c.arms[1].rotation.set(0, 0, 2.6 + Math.sin(t * 12) * .3); c.body.position.y = .62 + Math.abs(Math.sin(t * 8)) * .2; continue; }
        if (pose === "work") { c.arms[0].rotation.set(-1.2 + Math.sin(t * 10) * .5, 0, 0); c.arms[1].rotation.set(-1.2 - Math.sin(t * 10) * .5, 0, 0); c.body.rotation.x = .15; c.legs[0].rotation.x = c.legs[1].rotation.x = 0; continue; }
        c.body.rotation.x = run * .12;
        c.legs[0].rotation.x = sw * .9 * run; c.legs[1].rotation.x = -sw * .9 * run;
        c.arms[0].rotation.set(-sw * .8 * run, 0, .08); c.arms[1].rotation.set(sw * .8 * run, 0, -.08);
        var breathe = Math.sin(t * 2.2 + c.phase * .1) * .012 * (1 - run);
        c.body.position.y = .62 + Math.abs(Math.cos(c.phase)) * .07 * run + breathe;
        c.body.scale.set(1 + breathe, 1 - breathe * 1.5, 1);
        c.head.rotation.z = Math.sin(t * 1.3 + c.phase) * .04 * (1 - run);
      } else {
        c.phase += dt * (2 + c.speed * 2.2); var a = c.phase, amp = .55 * run;
        c.legs.forEach(function (L) { var ph = a + (L.front ? 0 : Math.PI) + (L.side > 0 ? Math.PI * .5 : 0), s = Math.sin(ph); L.up.rotation.x = s * amp; L.low.rotation.x = Math.max(0, -Math.cos(ph)) * amp * 1.2; });
        c.body.position.y = 1.15 + Math.abs(Math.sin(a)) * .08 * run + Math.sin(t * 1.8 + c.phase) * .01;
        c.neck.rotation.x = Math.sin(a * 2) * .06 * run + (run < .1 ? Math.sin(t * .6 + c.phase) * .08 : 0);
        c.tail.rotation.x = .2 + Math.sin(t * 3 + c.phase) * .15; c.tail.rotation.z = Math.sin(t * 2.3 + c.phase) * .25;
        c.head.rotation.y = run < .1 ? Math.sin(t * .4 + c.phase) * .25 : 0;
      }
    }
  };
  // Player controller: joystick/WASD moves c with acceleration, turning, collisions; camera follows.
  W.player = function (c, o) {
    o = o || {}; var self = this, vel = new T.Vector3(), MAX = o.speed || 5.2, ACC = 14;
    this.hero = c; this.follow(c.node, o.camera || {});
    if (o.joystick !== false) this.joystick();
    this.updaters.push(function (dt) {
      if (self.frozen) { vel.set(0, 0, 0); return; }
      var m = self.move(); vel.x = damp(vel.x, m.x * MAX, ACC * .6, dt); vel.z = damp(vel.z, m.z * MAX, ACC * .6, dt);
      c.position.x += vel.x * dt; c.position.z += vel.z * dt; self.collide(c.position, c.radius);
      if (m.amount > .1) c.node.rotation.y = damp(c.node.rotation.y, angleNear(c.node.rotation.y, Math.atan2(vel.x, vel.z)), 14, dt);
    });
    return c;
  };

  /* ---------- action pads ---------- */
  function glowTex(inner, outer) {
    var k = "g" + inner + outer; return TEX[k] || (TEX[k] = canvasTex(256, 256, function (g) {
      var gr = g.createRadialGradient(128, 128, 0, 128, 128, 128); gr.addColorStop(0, inner); gr.addColorStop(.62, inner); gr.addColorStop(.7, "#ffffff"); gr.addColorStop(.76, outer); gr.addColorStop(1, "rgba(0,0,0,0)");
      g.fillStyle = gr; g.fillRect(0, 0, 256, 256);
    }));
  }
  // A glowing floor pad. Standing on it fills a ring; when full, onComplete fires. o: {pos:[x,z], radius, color, time, label, icon, arrow:true, auto:true, trail:true, onEnter, onComplete, repeat}
  W.pad = function (o) {
    o = o || {}; var self = this, color = o.color || "#2f8cff", r = o.radius || 1.4, g = new T.Group();
    var base = new T.Mesh(new T.CircleGeometry(r * 1.35, 48), new T.MeshBasicMaterial({ map: glowTex("rgba(40,120,255,.55)", "rgba(80,170,255,.6)"), color: col(color).lerp(col("#ffffff"), .2), transparent: true, depthWrite: false, blending: T.AdditiveBlending, fog: false }));
    base.rotation.x = -Math.PI / 2; base.position.y = .03; g.add(base);
    var disc = new T.Mesh(new T.CircleGeometry(r * .78, 48), new T.MeshBasicMaterial({ color: col(color), transparent: true, opacity: .55, depthWrite: false })); disc.rotation.x = -Math.PI / 2; disc.position.y = .035; g.add(disc);
    var ring = new T.Mesh(new T.RingGeometry(r * .84, r * .98, 64), new T.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: .95, depthWrite: false })); ring.rotation.x = -Math.PI / 2; ring.position.y = .04; g.add(ring);
    var prog = new T.Mesh(new T.RingGeometry(r * .5, r * .78, 64, 1, 0, .001), new T.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: .9, depthWrite: false })); prog.rotation.x = -Math.PI / 2; prog.position.y = .045; g.add(prog);
    var arrow = null;
    if (o.arrow !== false) { arrow = new T.Group(); var am = mat(color, { emissive: color, glow: .9, rough: .3 }); var sh = mesh(rbox(.32, .5, .2, .06), am, 0, .55, 0, false); var hd = mesh(cone(.42, .45, 4), am, 0, .1, 0, false); hd.rotation.x = Math.PI; hd.rotation.y = Math.PI / 4; arrow.add(sh); arrow.add(hd); arrow.position.y = 2.2; g.add(arrow); }
    var p = o.pos || [0, 0]; g.position.set(p[0], 0, p[p.length - 1]); this.scene.add(g);
    var pad = { node: g, o: o, radius: r, progress: 0, on: false, done: false, enabled: o.enabled !== false, color: color, prog: prog, ring: ring, arrow: arrow, base: base,
      set: function (v) { pad.progress = Math.max(0, Math.min(1, v)); prog.geometry.dispose(); prog.geometry = new T.RingGeometry(r * .5, r * .78, 64, 1, Math.PI / 2, -Math.max(.001, pad.progress) * TAU); },
      enable: function (v) { pad.enabled = v !== false; g.visible = pad.enabled; if (pad.enabled) { pad.done = false; pad.set(0); } },
      remove: function () { self.scene.remove(g); self.pads.splice(self.pads.indexOf(pad), 1); } };
    this.pads.push(pad); if (o.trail !== false && !this.trailPad) this.trailPad = pad;
    g.visible = pad.enabled; return pad;
  };
  W.target = function (pad) { this.trailPad = pad || null; return this; };
  W._pads = function (dt, t) {
    var h = this.hero, self = this;
    this.pads.forEach(function (p) {
      if (!p.enabled) return; var pul = 1 + Math.sin(t * 4) * .04; p.base.scale.setScalar(pul); p.ring.scale.setScalar(1 + Math.sin(t * 4 + 1) * .02);
      if (p.arrow) { p.arrow.position.y = 2.1 + Math.sin(t * 4) * .22; p.arrow.rotation.y = t * .8; }
      if (!h || p.done) return;
      var dx = h.position.x - p.node.position.x, dz = h.position.z - p.node.position.z, inside = dx * dx + dz * dz < p.radius * p.radius;
      if (inside && !p.on) { p.on = true; if (p.o.onEnter) p.o.onEnter(p); if (root.Feel) { Feel.haptic && Feel.haptic("light"); Feel.sfx && Feel.sfx("pickup", { vol: .4 }); } }
      if (!inside && p.on) { p.on = false; if (p.o.onExit) p.o.onExit(p); }
      if (p.o.auto !== false) { var nv = inside ? p.progress + dt / (p.o.time || 1.2) : Math.max(0, p.progress - dt * 1.5); if (nv !== p.progress) p.set(nv); }
      if (p.progress >= 1 && !p.done) { p.done = true; self.burstAt(p.node.position, p.color); if (root.Feel) { Feel.haptic && Feel.haptic("success"); Feel.sfx && Feel.sfx("success"); } if (p.o.onComplete) p.o.onComplete(p); if (p.o.repeat) setTimeout(function () { p.done = false; p.set(0); }, (p.o.repeat === true ? 1 : p.o.repeat) * 1000); }
    });
    this._trail(t);
  };
  W._trail = function (t) {
    var n = 14;
    if (!this.trailMesh) { this.trailMesh = new T.InstancedMesh(new T.CircleGeometry(.16, 16), new T.MeshBasicMaterial({ color: col("#4aa3ff"), transparent: true, opacity: .9, depthWrite: false }), n); this.trailMesh.rotation.x = 0; this.trailMesh.frustumCulled = false; this.scene.add(this.trailMesh); }
    var tm = this.trailMesh, p = this.trailPad, h = this.hero, m4 = new T.Matrix4(), q = new T.Quaternion().setFromEuler(new T.Euler(-Math.PI / 2, 0, 0)), zero = new T.Vector3(0, 0, 0);
    tm.material.color.set(p ? p.color : "#4aa3ff");
    for (var i = 0; i < n; i++) {
      var vis = p && p.enabled && !p.done && h, sc = 0, x = 0, z = 0;
      if (vis) { var ax = h.position.x, az = h.position.z, bx = p.node.position.x, bz = p.node.position.z, dx = bx - ax, dz = bz - az, d = Math.sqrt(dx * dx + dz * dz), gap = 0.9, start = 0.9, fr = (t * 1.2) % 1;
        var at = start + (i + fr) * gap; if (at < d - p.radius * 1.1) { x = ax + dx / d * at; z = az + dz / d * at; sc = Math.min(1, (at - start) / 1.2) * (.8 + .2 * Math.sin(t * 6 - i)); } }
      m4.compose(new T.Vector3(x, .05, z), q, sc ? new T.Vector3(sc, sc, sc) : zero); tm.setMatrixAt(i, m4);
    }
    tm.instanceMatrix.needsUpdate = true;
  };

  /* ---------- particles (3D sparkle bursts) ---------- */
  /* ---------- VFX: one-line pooled particle effects ---------- */
  // world.vfx(pos, 'dust'|'sparks'|'sparkles'|'poof'|'confetti'|'hit', {color, count, scale})
  var VFX = {
    dust: { n: 10, col: ["#d9c29a", "#c8ae84"], sp: [1.2, 2], up: [.6, 1.4], g: 2, life: .7, size: .22, grow: 1.8, fade: true },
    sparks: { n: 16, col: ["#fff2a8", "#ffb03a", "#ff7a1a"], sp: [5, 9], up: [1, 4], g: 18, life: .35, size: .07, glow: true, stretch: true },
    sparkles: { n: 20, col: ["#fff6c0", "#ffd34d", "#ffffff"], sp: [1.5, 3.5], up: [3, 6], g: 6, life: .9, size: .1, glow: true, spin: true },
    poof: { n: 14, col: ["#f2f2f2", "#d6d6dc", "#bfc0c8"], sp: [1.5, 3], up: [.5, 2], g: -1, life: .8, size: .35, grow: 2.2, fade: true },
    confetti: { n: 40, col: ["#ff4d6d", "#ffd34d", "#4dd2ff", "#7ee36b", "#b26bff"], sp: [3, 6], up: [6, 10], g: 9, life: 1.8, size: .12, flat: true, spin: true, drag: 1.8 },
    hit: { n: 10, col: ["#ffffff", "#ffe08a"], sp: [3, 6], up: [0, 2], g: 0, life: .22, size: .14, glow: true, grow: .2 }
  };
  var VFX_MAX = 600;
  W.vfx = function (pos, kind, o) {
    o = o || {}; var P = VFX[kind] || VFX.sparkles, self = this; if (!pos) return this;
    var p = pos.isVector3 ? pos : pos.node ? pos.node.position : pos.position ? pos.position : new T.Vector3(pos[0], pos.length === 2 ? .3 : pos[1], pos.length === 2 ? pos[1] : pos[2]);
    this._vfxLive = this._vfxLive || 0; var n = Math.min(o.count || P.n, VFX_MAX - this._vfxLive); if (n <= 0) return this;
    var s = o.scale || 1, g = P.flat ? geo("vfxq", function () { return new T.PlaneGeometry(1, .6); }) : sph(.5, 6, 4), parts = [];
    for (var i = 0; i < n; i++) {
      var c = o.color || P.col[i % P.col.length], key = "vfx" + c + (P.glow ? "g" : "") + (P.fade ? "f" : "");
      var mm = MATS[key] || (MATS[key] = new T.MeshBasicMaterial({ color: col(c), transparent: true, depthWrite: false, side: T.DoubleSide, blending: P.glow ? T.AdditiveBlending : T.NormalBlending, fog: !P.glow }));
      var m = new T.Mesh(g, P.fade ? mm.clone() : mm), a = Math.random() * TAU, sp = (P.sp[0] + Math.random() * (P.sp[1] - P.sp[0])) * s;
      m.position.set(p.x, (p.y || 0) + .3 * s, p.z); m.scale.setScalar(P.size * s * (.7 + Math.random() * .6)); m.userData.s0 = m.scale.x;
      m.userData.v = new T.Vector3(Math.cos(a) * sp, (P.up[0] + Math.random() * (P.up[1] - P.up[0])) * s, Math.sin(a) * sp);
      m.userData.w = new T.Vector3(Math.random() * 10, Math.random() * 10, Math.random() * 10);
      m.renderOrder = 5; this.scene.add(m); parts.push(m);
    }
    this._vfxLive += n; var life = 0, L = (o.life || P.life) * (.9 + Math.random() * .2);
    this.updaters.push(function tick(dt) {
      life += dt; var t = Math.min(1, life / L);
      for (var j = 0; j < parts.length; j++) { var m = parts[j], v = m.userData.v; v.y -= P.g * dt; if (P.drag) v.multiplyScalar(Math.exp(-P.drag * dt)); m.position.addScaledVector(v, dt);
        if (m.position.y < .02 && P.g > 0) { m.position.y = .02; v.y *= -.3; v.x *= .6; v.z *= .6; }
        if (P.spin) { m.rotation.x += m.userData.w.x * dt; m.rotation.y += m.userData.w.y * dt; }
        if (P.stretch) m.lookAt(m.position.x + v.x, m.position.y + v.y, m.position.z + v.z);
        var sc = m.userData.s0 * (P.grow ? 1 + (P.grow - 1) * t : 1 - t * t); m.scale.setScalar(Math.max(.001, sc)); if (P.stretch) m.scale.z = sc * 4;
        if (P.fade) m.material.opacity = 1 - t; }
      if (t >= 1) { parts.forEach(function (m) { self.scene.remove(m); if (P.fade) m.material.dispose(); }); self._vfxLive -= parts.length; var ix = self.updaters.indexOf(tick); if (ix >= 0) self.updaters.splice(ix, 1); }
    });
    return this;
  };
  W.burstAt = function (pos, color) {
    var self = this, n = 18, geo2 = sph(.09, 6, 4), mm = new T.MeshBasicMaterial({ color: col(color || "#ffd34d") }), parts = [];
    for (var i = 0; i < n; i++) { var m = new T.Mesh(geo2, mm), a = i / n * TAU; m.position.set(pos.x, .4, pos.z); m.v = new T.Vector3(Math.cos(a) * (2 + Math.random() * 2), 4 + Math.random() * 3, Math.sin(a) * (2 + Math.random() * 2)); this.scene.add(m); parts.push(m); }
    var life = 0; this.updaters.push(function tick(dt) { life += dt; parts.forEach(function (m) { m.v.y -= 14 * dt; m.position.addScaledVector(m.v, dt); m.scale.setScalar(Math.max(0, 1 - life / .9)); });
      if (life > .9) { parts.forEach(function (m) { self.scene.remove(m); }); self.updaters.splice(self.updaters.indexOf(tick), 1); } });
  };

  /* ---------- world-space bubbles (status above heads) ---------- */
  // o: {icon:'🧲' or svg html, bar:0..1, color, offset:height, text}
  W.bubble = function (target, o) {
    o = o || {}; var b = el("div", "st-bubble"), ic = el("div", "st-bubble-icon", o.icon || ""), bar = el("div", "st-bubble-bar"), fill = el("i");
    bar.appendChild(fill); b.appendChild(ic); b.appendChild(bar); this.world.appendChild(b);
    var B = { el: b, target: target.node || target, offset: o.offset || 2.6, icon: function (h) { ic.innerHTML = h; return B; }, bar: function (v, c) { fill.style.width = Math.round(Math.max(0, Math.min(1, v)) * 100) + "%"; if (c) fill.style.background = c; return B; }, show: function (v) { b.style.display = v === false ? "none" : ""; return B; }, remove: function () { b.remove(); } };
    if (o.bar == null) bar.style.display = "none"; else B.bar(o.bar, o.color);
    if (!o.icon) ic.style.display = "none";
    this.bubbles.push(B); return B;
  };
  W._bubbles = function () {
    var v = new T.Vector3(), w = this.stage.clientWidth, h = this.stage.clientHeight;
    for (var i = this.bubbles.length - 1; i >= 0; i--) { var B = this.bubbles[i]; if (!B.el.isConnected) { this.bubbles.splice(i, 1); continue; }
      B.target.getWorldPosition(v); v.y += B.offset; v.project(this.camera); var on = v.z < 1 && Math.abs(v.x) < 1.2 && Math.abs(v.y) < 1.2;
      B.el.style.visibility = on ? "" : "hidden"; if (on) B.el.style.transform = "translate(" + ((v.x + 1) / 2 * w).toFixed(1) + "px," + ((1 - v.y) / 2 * h).toFixed(1) + "px) translate(-50%,-100%)"; }
  };

  /* ---------- HUD ---------- */
  var ICONS = {
    map: '<svg viewBox="0 0 24 24"><path fill="#e9d8a6" d="M3 6l6-2 6 2 6-2v14l-6 2-6-2-6 2z"/><path fill="#7fbf4d" d="M9 4v14l-6 2V6z"/><path fill="#5fb4f0" d="M15 6v14l6-2V4z"/><path fill="#e8433a" d="M15 3a3 3 0 0 1 3 3c0 2.2-3 5-3 5s-3-2.8-3-5a3 3 0 0 1 3-3z"/><circle cx="15" cy="6" r="1.1" fill="#fff"/></svg>',
    gear: '<svg viewBox="0 0 24 24"><path fill="#fff" d="M12 8.5A3.5 3.5 0 1 0 12 15.5 3.5 3.5 0 0 0 12 8.5zm8.6 2.3l-1.9-.4a7 7 0 0 0-.7-1.6l1.1-1.6-1.6-1.6-1.6 1.1a7 7 0 0 0-1.6-.7l-.4-1.9h-2.2l-.4 1.9a7 7 0 0 0-1.6.7L6.1 5.6 4.5 7.2l1.1 1.6a7 7 0 0 0-.7 1.6l-1.9.4v2.2l1.9.4c.2.6.4 1.1.7 1.6l-1.1 1.6 1.6 1.6 1.6-1.1c.5.3 1 .5 1.6.7l.4 1.9h2.2l.4-1.9c.6-.2 1.1-.4 1.6-.7l1.6 1.1 1.6-1.6-1.1-1.6c.3-.5.5-1 .7-1.6l1.9-.4z"/></svg>',
    cart: '<svg viewBox="0 0 24 24"><path fill="#fff" d="M2 3h3l2.4 11.2a2 2 0 0 0 2 1.6h8.2a2 2 0 0 0 2-1.5L21.5 7H6.2"/><circle cx="9.5" cy="20" r="1.7" fill="#fff"/><circle cx="17.5" cy="20" r="1.7" fill="#fff"/></svg>',
    horse: '<svg viewBox="0 0 64 64"><path fill="#fff" d="M20 14l6 4 10-2 8 6 8 2 6 8-4 4-6-3-4 3 2 8 4 8h-4l-5-8-3-6-9 2-6 4 2 10h-4l-4-10 3-8-6-4-6 6 2 8-4 0-2-10 6-10 4-6z"/></svg>',
    plus: '<svg viewBox="0 0 24 24"><path fill="#fff" d="M10 4h4v6h6v4h-6v6h-4v-6H4v-4h6z"/></svg>'
  };
  // hud({ coins, onCoinsPlus, quest:{title,sub,avatar,progress,count}, buttons:[{icon:'map'|'gear'|svg, onClick}], shop:{label,onClick}, action:{label, icon, onPress} })
  W.hud = function (o) {
    o = o || {}; var self = this, top = el("div", "st-top");
    var coin = el("div", "st-coins", '<span class="st-coin"></span><b>0</b>'); top.appendChild(coin);
    if (o.onCoinsPlus !== false) { var pl = el("button", "st-btn st-plus", ICONS.plus); pl.setAttribute("aria-label", "Get more coins"); pl.onclick = function () { o.onCoinsPlus && o.onCoinsPlus(); }; coin.appendChild(pl); }
    var right = el("div", "st-right"); top.appendChild(right);
    (o.buttons || [{ icon: "map" }, { icon: "gear", onClick: function () { root.Kit && Kit.settings && Kit.settings(); } }]).forEach(function (b) { var e = el("button", "st-btn st-icon" + (b.icon === "map" ? " st-light" : ""), ICONS[b.icon] || b.icon); e.setAttribute("aria-label", b.label || b.icon); e.onclick = function () { b.onClick && b.onClick(); }; right.appendChild(e); });
    if (o.shop !== false) { var sp = el("button", "st-btn st-shop", ICONS.cart + "<span>" + ((o.shop && o.shop.label) || "Shop") + "</span>"); sp.onclick = function () { o.shop && o.shop.onClick && o.shop.onClick(); }; right.appendChild(sp); this.shopBtn = sp; }
    this.ui.appendChild(top);
    this.coinEl = coin; this._coinB = coin.querySelector("b"); this.setCoins(o.coins || 0);
    var q = el("div", "st-quest", '<div class="st-ava"></div><div class="st-qt"><b></b><span></span></div><div class="st-qp"><em></em><div class="st-qbar"><i></i></div></div>'); this.ui.appendChild(q); this.questEl = q;
    if (o.quest) this.quest(o.quest); else q.style.display = "none";
    var act = el("button", "st-action", '<span class="st-aico"></span><span class="st-alab"></span><svg class="st-aring" viewBox="0 0 100 100"><circle cx="50" cy="50" r="47"/></svg>'); this.ui.appendChild(act); this.actionEl = act;
    act.addEventListener("pointerdown", function (e) { e.stopPropagation(); act.classList.add("press"); self._actionHeld = true; if (self._action && self._action.onPress) self._action.onPress(); });
    ["pointerup", "pointerleave", "pointercancel"].forEach(function (n) { act.addEventListener(n, function () { act.classList.remove("press"); self._actionHeld = false; }); });
    this.action(o.action || null);
    return this;
  };
  W.action = function (a) { this._action = a; if (!this.actionEl) return this; this.actionEl.classList.toggle("show", !!a); if (a) { this.actionEl.querySelector(".st-aico").innerHTML = ICONS[a.icon] || a.icon || ICONS.horse; this.actionEl.querySelector(".st-alab").textContent = a.label || ""; } return this; };
  W.actionProgress = function (v) { if (this.actionEl) this.actionEl.querySelector("circle").style.strokeDashoffset = String(296 * (1 - Math.max(0, Math.min(1, v)))); return this; };
  W.quest = function (q) {
    var e = this.questEl; if (!e) return this; if (!q) { e.style.display = "none"; return this; } e.style.display = "";
    e.querySelector(".st-ava").innerHTML = q.avatar || "🤠"; e.querySelector("b").textContent = q.title || ""; e.querySelector(".st-qt span").textContent = q.sub || "";
    e.querySelector("em").textContent = q.count || ""; e.querySelector(".st-qbar i").style.width = Math.round((q.progress || 0) * 100) + "%";
    e.classList.remove("pop"); void e.offsetWidth; e.classList.add("pop"); return this;
  };
  W.setCoins = function (n) { this.coins = n; if (this._coinB) this._coinB.textContent = Math.round(n).toLocaleString("en-US"); return this; };
  // Coins fly from a world position into the coin pill, then the counter ticks up.
  W.coinsFly = function (from, amount, o) {
    o = o || {}; var self = this, p = this.project(from.isVector3 ? from : from.node ? from.node.position : new T.Vector3(from[0], from[1] || 1, from[2])), n = Math.min(12, Math.max(3, Math.round(amount / 5))), per = amount / n, done = 0;
    var target = this.coinEl ? this.coinEl.querySelector(".st-coin").getBoundingClientRect() : { left: 30, top: 30, width: 0, height: 0 }, sb = this.stage.getBoundingClientRect(), tx = target.left - sb.left + target.width / 2, ty = target.top - sb.top + target.height / 2;
    for (var i = 0; i < n; i++) (function (i) {
      var c = el("div", "st-flycoin"); self.ui.appendChild(c); var sx = p[0] + (Math.random() - .5) * 60, sy = p[1] - 30 + (Math.random() - .5) * 40;
      c.style.transform = "translate(" + p[0] + "px," + p[1] + "px) scale(.4)";
      setTimeout(function () { c.style.transition = "transform .18s ease-out"; c.style.transform = "translate(" + sx + "px," + sy + "px) scale(1)"; }, 20 + i * 35);
      setTimeout(function () { c.style.transition = "transform .55s cubic-bezier(.5,-0.3,.7,.4)"; c.style.transform = "translate(" + tx + "px," + ty + "px) scale(.7)"; }, 240 + i * 45);
      setTimeout(function () { c.remove(); done++; self.setCoins(self.coins + per); if (self.coinEl) { self.coinEl.classList.remove("bump"); void self.coinEl.offsetWidth; self.coinEl.classList.add("bump"); } if (root.Feel && Feel.sfx) Feel.sfx("coin", { vol: .35, pitch: 1 + i * .04 }); if (done === n) { self.setCoins(Math.round(self.coins)); o.onDone && o.onDone(); } }, 800 + i * 45);
    })(i);
    if (root.Feel && Feel.haptic) Feel.haptic("success");
  };
  W.toast = function (text) { var t = el("div", "st-toast", text); this.ui.appendChild(t); setTimeout(function () { t.classList.add("out"); }, 1600); setTimeout(function () { t.remove(); }, 2100); };

  /* ---------- juice: squash & stretch, jump/land, collect-to-HUD, impacts ---------- */
  function sqState(self, obj) {
    var q = obj.userData._sq; if (q) return q;
    q = obj.userData._sq = { x: 0, v: 0, hold: 0, base: obj.scale.clone() };
    if (!self._sqList) { self._sqList = []; self.updaters.push(function (dt) {
      for (var i = self._sqList.length - 1; i >= 0; i--) { var o = self._sqList[i], s = o.userData._sq; if (!o.parent && !o.isScene) { self._sqList.splice(i, 1); continue; }
        var h = Math.max(1e-4, dt); for (var n = 0; n < 2; n++) { var acc = -s.k * (s.x - s.hold) - s.c * s.v; s.v += acc * h / 2; s.x += s.v * h / 2; }
        var y = Math.max(.35, 1 + s.x), xz = 1 / Math.sqrt(y); o.scale.set(s.base.x * xz, s.base.y * y, s.base.z * xz);
        if (Math.abs(s.x - s.hold) < 1e-3 && Math.abs(s.v) < 1e-3 && !s.hold) { s.x = 0; s.v = 0; o.scale.copy(s.base); self._sqList.splice(i, 1); } } }); }
    return q;
  }
  // squash(obj, amount): negative squashes (landing), positive stretches (launch). Volume is preserved; a spring overshoots and settles.
  W.squash = function (obj, amt, o) { if (!obj) return this; o = o || {}; var s = sqState(this, obj); s.k = o.stiffness || 320; s.c = o.damping || 14; s.v += (amt == null ? -.3 : amt) * (o.snap || 18); if (this._sqList.indexOf(obj) < 0) this._sqList.push(obj); return this; };
  // stretch(obj, vy): hold an airborne stretch from vertical speed every frame (0 to release)
  W.stretch = function (obj, vy) { if (!obj) return this; var s = sqState(this, obj); s.k = s.k || 320; s.c = s.c || 14; s.hold = Math.max(-.25, Math.min(.3, (vy || 0) * .022)); if (this._sqList.indexOf(obj) < 0) this._sqList.push(obj); return this; };
  // jump(obj, launch): crouch anticipation, then launch() with a stretch, sound and haptic tick
  W.jump = function (obj, launch, o) { o = o || {}; var self = this, F = root.Feel; this.squash(obj, -.28); setTimeout(function () { self.squash(obj, .42); if (F) { F.sfx && F.sfx(o.sfx || "jump", { vol: .5 }); F.haptic && F.haptic("light"); } if (launch) launch(); }, o.anticipation == null ? 70 : o.anticipation); return this; };
  // land(obj, impact 0..1+): squash, dust ring, camera thump for hard landings
  W.land = function (obj, impact) { var k = Math.max(.15, Math.min(1.2, impact == null ? .5 : impact)), F = root.Feel; this.stretch(obj, 0); this.squash(obj, -.22 - k * .25); if (obj) this.vfx(obj.position, "dust", { count: Math.round(4 + k * 8) }); if (k > .6) { this.shake(k * .35, .25); this.kick([0, -k * .25, 0]); } if (F) { F.haptic && F.haptic(k > .6 ? "medium" : "light"); F.sfx && F.sfx("land", { vol: .3 + k * .3 }); } return this; };
  // impact(pos, strength): hit-stop, shake, sparks, FOV punch, haptic — one call for any big hit
  W.impact = function (pos, k, o) { o = o || {}; k = k == null ? .6 : k; var F = root.Feel; if (pos) this.vfx(pos, o.vfx || "hit", { color: o.color }); this.shake(k * .5, .3); this.punch(-k * 4); if (F) { F.hitStop && F.hitStop(40 + k * 60); F.haptic && F.haptic(k > .7 ? "heavy" : "medium"); F.sfx && F.sfx(o.sfx || "hit", { vol: .4 + k * .4 }); } return this; };
  // screen point (px, relative to the Kit root/stage) of a world position
  W.toScreen = function (pos) { var v = (pos.isVector3 ? pos.clone() : pos.position ? pos.position.clone() : new T.Vector3(pos[0], pos[1], pos[2])).project(this.camera), r = this.canvas.getBoundingClientRect(), b = (root.Kit && Kit.root ? Kit.root : this.stage).getBoundingClientRect(); return [r.left - b.left + (v.x * .5 + .5) * r.width, r.top - b.top + (-v.y * .5 + .5) * r.height]; };
  // collect(pos, { to: hudEl, kind:'coin'|'gem', n, value, color, onDone }): sparkle burst in the world, items fly to the HUD on an elastic curve, HUD pops, haptic micro-ticks, +value floats
  W.collect = function (pos, o) { o = o || {}; var F = root.Feel, p = pos && (pos.isVector3 ? pos : pos.position || pos), self = this; if (p) { this.vfx(p, "sparkles", { color: o.color, count: 8 }); if (pos.isObject3D) this.squash(pos, .35); }
    var sp = p ? this.toScreen(p) : [0, 0]; if (F && F.float && o.value != null) F.float("+" + o.value, sp[0], sp[1] - 20, { color: o.color });
    if (F && F.reward && o.to) F.reward({ n: Math.max(1, Math.min(o.n || 5, 12)), kind: o.kind || "coin", color: o.color }, sp, o.to, o.onDone);
    else { if (F) { F.sfx && F.sfx(o.kind === "gem" ? "pickup" : "coin"); F.haptic && F.haptic("selection"); if (o.to && F.pop) F.pop(o.to); } if (o.onDone) setTimeout(o.onDone, 0); }
    return this; };

  /* ---------- main loop ---------- */
  W.loop = function (fn) {
    var self = this, last = performance.now(), fA = 0, fN = 0;
    function frame(now) {
      self._raf = requestAnimationFrame(frame);
      if (document.hidden || (root.Kit && Kit.paused)) { last = now; return; }
      var dt = Math.max(0, Math.min(.05, (now - last) / 1000)); last = now; if (root.Feel && Feel.dt) dt = Feel.dt(dt);
      self.time = (self.time || 0) + dt; var t = self.time;
      for (var i = self.updaters.length - 1; i >= 0; i--) if (self.updaters[i]) self.updaters[i](dt, t);
      if (fn) fn(dt, t);
      tickAssets(self, dt); self._animate(dt, t); self._pads(dt, t); self.step(dt, t);
      fA += dt; fN++; if (fA > .5) { self.stats.fps = Math.round(fN / fA); fA = 0; fN = 0; }
    }
    this._raf = requestAnimationFrame(frame); return this;
  };
  W.step = function (dt, t) {
    var c = this.cam;
    if (c.follow && c.target.distanceTo(c.follow.position) > 8) { this._snapCamera(); }
    if (c.follow) { c.target.x = damp(c.target.x, c.follow.position.x, c.stiff, dt); c.target.z = damp(c.target.z, c.follow.position.z, c.stiff, dt); c.target.y = damp(c.target.y, c.follow.position.y + .6, c.stiff, dt); }
    var want = this._camPos(new T.Vector3()); c.pos.lerp(want, 1 - Math.exp(-8 * dt)); this.camera.position.copy(c.pos);
    // velocity look-ahead: the camera drifts toward where the hero is heading
    if (c.follow && dt > 0) { var fp = c.follow.position, lp = this._lastFollow || (this._lastFollow = fp.clone()), lv = this._leadV || (this._leadV = new T.Vector3());
      var vx = (fp.x - lp.x) / dt, vz = (fp.z - lp.z) / dt; lp.copy(fp); var k = Math.min(1, 1 - Math.exp(-3 * dt));
      lv.x += (Math.max(-12, Math.min(12, vx)) * .18 - lv.x) * k; lv.z += (Math.max(-12, Math.min(12, vz)) * .18 - lv.z) * k;
      this.camera.position.x += lv.x; this.camera.position.z += lv.z; }
    var aim = this._aim(this._aimV || (this._aimV = new T.Vector3())); if (this._leadV && c.follow) { aim.x += this._leadV.x; aim.z += this._leadV.z; }
    // trauma shake: quadratic falloff feels punchy, not jittery
    if (this._trauma > 0.001) { var tr = this._trauma * this._trauma * (this._shakeAmp || 1) * shakeScale(), st = (this.time || 0) * 32, nz = function (s) { return Math.sin(st * 1.13 + s) * .6 + Math.sin(st * 2.71 + s * 3.1) * .4; };
      this.camera.position.x += nz(1) * tr * .5; this.camera.position.y += nz(7) * tr * .5; aim.x += nz(13) * tr * .2; aim.y += nz(19) * tr * .2; this._trauma = Math.max(0, this._trauma - dt / (this._shakeDur || .4)); }
    // recoil kick: a sharp spring push that settles back
    var kk = this._kick; if (kk && (kk.lengthSq() > 1e-6)) { this.camera.position.add(kk); aim.addScaledVector(kk, .3); kk.multiplyScalar(Math.exp(-14 * dt)); }
    // FOV feel: widen with speed (sense of acceleration) plus decaying punches on impacts/boosts
    if (this._fovSet != null && Math.abs(this.camera.fov - this._fovSet) > .01) this._baseFov = this.camera.fov; // game set its own FOV: adopt it as the base
    if (c.fovKick !== 0) { var spd = this._leadV ? Math.hypot(this._leadV.x, this._leadV.z) / .18 : 0, want = this._baseFov + Math.min(spd, c.fovMaxSpeed || 14) * (c.fovKick == null ? .32 : c.fovKick) + (this._fovPunch || 0);
      this._fovPunch = (this._fovPunch || 0) * Math.exp(-6 * dt); var nf = damp(this.camera.fov, want, 5, dt); if (Math.abs(nf - this.camera.fov) > .01) { this.camera.fov = nf; this.camera.updateProjectionMatrix(); } this._fovSet = this.camera.fov; }
    this.camera.lookAt(aim);
    this.sun.position.copy(c.target).add(this.sunOffset); this.sun.target.position.copy(c.target); this.sky.position.copy(this.camera.position);
    if (this.rim) { this.rim.position.set(c.target.x - this.sunOffset.x, c.target.y + 10, c.target.z - this.sunOffset.z); this.rim.target.position.copy(c.target); }
    this._bubbles();
    this._present();
    var info = this.renderer.info.render; this.stats.draws = info.calls; this.stats.tris = info.triangles;
  };
  W.render = function () { this.step(0, this.time || 0); };

  /* ---------- the prop kit: art-directed, rounded, warm ---------- */
  var K = {};
  K.fence = function (len, o) { o = o || {}; var g = new T.Group(), m = mat(o.color || "#b37a48", { map: woodTex(), rough: .85 }), posts = Math.max(2, Math.round(len / 2) + 1), step = len / (posts - 1);
    for (var i = 0; i < posts; i++) { var p = mesh(rbox(.24, 1.2, .24, .05), m, -len / 2 + i * step, .6, 0); g.add(p); g.add(mesh(rbox(.3, .08, .3, .03), mat("#8a5a32"), -len / 2 + i * step, 1.22, 0)); }
    [.45, .9].forEach(function (y) { var r = mesh(rbox(len + .3, .16, .1, .04), m, 0, y, .05); r.rotation.z = (Math.random() - .5) * .02; g.add(r); });
    return g; };
  K.pen = function (w, d, o) { var g = new T.Group(), gap = (o && o.gate) || 0; var a = K.fence(w); a.position.z = -d / 2; g.add(a); var b = K.fence(w - gap); b.position.set(gap / 2, 0, d / 2); g.add(b);
    [-1, 1].forEach(function (s) { var f = K.fence(d); f.rotation.y = Math.PI / 2; f.position.x = s * w / 2; g.add(f); }); return g; };
  K.barn = function (o) { o = o || {}; var g = new T.Group(), w = o.w || 7, d = o.d || 6, h = o.h || 3.4, wall = mat(o.color || "#a35a33", { map: woodTex(), rough: .9 }), trim = mat(o.trim || "#f3e6cf"), roof = mat("#ffffff", { map: roofTex(), rough: .8 });
    g.add(mesh(rbox(w, h, d, .08), wall, 0, h / 2, 0));
    var tri = new T.Shape(); tri.moveTo(-w / 2, 0); tri.lineTo(w / 2, 0); tri.lineTo(0, h * .55); tri.lineTo(-w / 2, 0);
    var gab = new T.Mesh(new T.ExtrudeGeometry(tri, { depth: d - .1, bevelEnabled: false }), wall); gab.position.set(0, h, -d / 2 + .05); gab.castShadow = gab.receiveShadow = true; g.add(gab);
    var rl = Math.sqrt(w * w / 4 + h * h * .3) + .5;
    [-1, 1].forEach(function (s) { var r = mesh(rbox(rl, .18, d + .9, .05), roof, s * w / 4, h + h * .28, 0); r.rotation.z = -s * Math.atan2(h * .55, w / 2); g.add(r); });
    g.add(mesh(rbox(.3, .3, d + 1, .08), mat("#6b3a1e"), 0, h + h * .55 + .05, 0));
    var dw = Math.min(2.6, w * .4), door = new T.Group(); door.position.set(0, 0, d / 2 + .02); g.add(door);
    door.add(mesh(rbox(dw + .3, 2.5, .12, .04), trim, 0, 1.25, 0)); door.add(mesh(rbox(dw, 2.3, .14, .03), mat("#7a3e22", { map: woodTex() }), 0, 1.15, .02));
    [1, -1].forEach(function (s) { var x = mesh(rbox(.12, 2.9, .05, .02), trim, 0, 1.15, .1); x.rotation.z = s * .72; x.scale.y = .95; door.add(x); });
    [-1, 1].forEach(function (s) { var win = mesh(rbox(.9, .8, .1, .04), mat("#ffd98a", { emissive: "#ffb347", glow: .35 }), s * w * .33, h * .62, d / 2 + .03, false); g.add(win); g.add(mesh(rbox(1.08, .98, .06, .03), trim, s * w * .33, h * .62, d / 2 + .01)); });
    return g; };
  K.stall = function (o) { o = o || {}; var g = new T.Group(), wm = mat(o.color || "#9b6a3f", { map: woodTex() }), w = o.w || 3, d = o.d || 2.6, h = o.h || 2.6;
    g.add(mesh(rbox(.25, h, .25, .05), wm, -w / 2, h / 2, d / 2)); g.add(mesh(rbox(.25, h, .25, .05), wm, w / 2, h / 2, d / 2));
    g.add(mesh(rbox(w, h, .2, .05), wm, 0, h / 2, -d / 2)); var rf = mesh(rbox(w + .8, .16, d + .8, .05), mat("#ffffff", { map: roofTex() }), 0, h + .25, 0); rf.rotation.x = .18; g.add(rf);
    g.add(mesh(rbox(w, 1.1, .16, .04), wm, 0, .55, d / 2)); return g; };
  K.tree = function (o) { o = o || {}; var g = new T.Group(), r = rng(o.seed || 1), kind = o.kind || "round", s = o.size || 1;
    var trunk = mesh(cyl(.16 * s, .26 * s, 1.6 * s, 8), mat("#7a4f2e", { rough: .95 }), 0, .8 * s, 0); g.add(trunk);
    if (kind === "pine") { var pm = mat(o.color || "#2f6f45", { rough: .9, flat: true }); for (var i = 0; i < 4; i++) g.add(mesh(cone((1.5 - i * .3) * s, 1.3 * s, 9), pm, 0, (1.6 + i * .75) * s, 0)); }
    else { var cs = [o.color || "#5aa83c", "#6fbe48", "#4a9432"]; for (var j = 0; j < 5; j++) { var b = mesh(sph((.9 + r() * .5) * s, 14, 10), mat(cs[j % 3], { rough: .9 }), (r() - .5) * 1.4 * s, (2.2 + r() * .9) * s, (r() - .5) * 1.4 * s); b.scale.y = .85; g.add(b); } }
    return g; };
  K.bush = function (o) { o = o || {}; var g = new T.Group(), r = rng(o.seed || 2), m = mat(o.color || "#4f9a38", { rough: .9 }); for (var i = 0; i < 4; i++) g.add(mesh(sph(.35 + r() * .25, 12, 8), m, (r() - .5) * .8, .3 + r() * .2, (r() - .5) * .5)); if (o.flowers !== false) { var fc = o.flowerColor || "#ff8fb1"; for (var k = 0; k < 6; k++) g.add(mesh(sph(.07, 6, 4), mat(fc, { rough: .5 }), (r() - .5) * .9, .45 + r() * .35, (r() - .5) * .6 + .1, false)); } return g; };
  // a field of little flowers in one instanced draw: area [w,d] around the position
  K.flowers = function (o) { o = o || {}; var n = o.count || 60, r = rng(o.seed || 9), w = (o.area || [4, 4])[0], d = (o.area || [4, 4])[1], cols = o.colors || ["#ffffff", "#ffd84d", "#ff8fb1", "#c58cff"];
    var g = new T.Group(), head = new T.InstancedMesh(sph(.08, 6, 4), new T.MeshStandardMaterial({ roughness: .6 }), n), stem = new T.InstancedMesh(cyl(.015, .015, .3, 4), mat("#4f8f30"), n), m4 = new T.Matrix4(), c = new T.Color();
    for (var i = 0; i < n; i++) { var x = (r() - .5) * w, z = (r() - .5) * d, hgt = .22 + r() * .15; m4.makeTranslation(x, hgt, z); head.setMatrixAt(i, m4); head.setColorAt(i, c.set(cols[i % cols.length])); m4.makeTranslation(x, hgt / 2, z); stem.setMatrixAt(i, m4); }
    g.add(head); g.add(stem); return g; };
  K.rock = function (o) { o = o || {}; var m = mesh(geo("rock" + (o.seed || 1), function () { var gg = new T.IcosahedronGeometry(.6, 1), p = gg.attributes.position, r = rng(o.seed || 1); for (var i = 0; i < p.count; i++) p.setXYZ(i, p.getX(i) * (.8 + r() * .4), p.getY(i) * (.6 + r() * .3), p.getZ(i) * (.8 + r() * .4)); gg.computeVertexNormals(); return gg; }), mat(o.color || "#9aa0a6", { flat: true })); m.position.y = .2; m.scale.setScalar(o.size || 1); var g = new T.Group(); g.add(m); return g; };
  K.barrel = function (o) { var g = new T.Group(), b = mesh(geo("barrel", function () { var pts = []; for (var i = 0; i <= 8; i++) { var y = i / 8; pts.push(new T.Vector2(.36 + Math.sin(y * Math.PI) * .07, y * .95)); } return new T.LatheGeometry(pts, 16); }), mat("#a8703e", { map: woodTex() })); g.add(b); [.12, .83].forEach(function (y) { g.add(mesh(cyl(.4, .4, .06, 16), mat("#4a4a52", { metal: .6, rough: .4 }), 0, y, 0)); }); g.add(mesh(cyl(.36, .36, .02, 16), mat("#7a4a26"), 0, .95, 0)); if (o && o.water) g.add(mesh(cyl(.33, .33, .02, 16), mat("#4fa7e0", { rough: .1 }), 0, .9, 0, false)); return g; };
  K.crate = function (o) { o = o || {}; var s = o.size || .9, g = new T.Group(), wm = mat("#b8844f", { map: woodTex() }), dm = mat("#8a5a32"); g.add(mesh(rbox(s, s * .8, s, .04), wm, 0, s * .4, 0)); [-1, 1].forEach(function (k) { g.add(mesh(rbox(s * 1.02, .08, s * 1.02, .02), dm, 0, s * .4 + k * s * .36, 0)); }); return g; };
  K.hay = function (o) { o = o || {}; var g = new T.Group(), hm = mat("#e8c45c", { rough: 1 }), b = mesh(rbox(1.3, .8, .9, .18), hm, 0, .4, 0); g.add(b); [-.35, .35].forEach(function (x) { g.add(mesh(rbox(.05, .82, .92, .02), mat("#b8862e"), x, .4, 0)); }); var r = rng(4); for (var i = 0; i < 18; i++) { var s = mesh(cyl(.01, .01, .3, 3), mat("#f2d77a"), (r() - .5) * 1.3, .8, (r() - .5) * .9, false); s.rotation.set(r() * 2, 0, r() * 2); g.add(s); } return g; };
  K.cart = function (o) { var g = new T.Group(), body = mat("#7d8a8e", { metal: .5, rough: .45 }); var tray = mesh(rbox(1.5, .55, 1, .12), body, 0, .75, 0); g.add(tray); g.add(mesh(rbox(1.3, .2, .82, .1), mat("#e8c45c", { rough: 1 }), 0, 1.02, 0)); var wh = mesh(cyl(.35, .35, .12, 16), mat("#5a3a22", { map: woodTex() }), .85, .35, 0); wh.rotation.x = Math.PI / 2; g.add(wh); [-1, 1].forEach(function (s) { var h = mesh(cyl(.04, .04, 1.4, 6), mat("#7a4a26"), -1.2, .75, s * .3); h.rotation.z = 1.2; g.add(h); }); return g; };
  K.lantern = function (o) { o = o || {}; var g = new T.Group(), h = o.height || 2.2, blk = mat("#2b2b30", { metal: .5, rough: .4 }); if (o.post !== false) g.add(mesh(rbox(.16, h, .16, .04), mat("#6b4a2e", { map: woodTex() }), 0, h / 2, 0));
    var lamp = new T.Group(); lamp.position.y = o.post === false ? .3 : h + .25; g.add(lamp); lamp.add(mesh(cyl(.2, .16, .38, 6), mat("#ffd27a", { emissive: "#ffb340", glow: 1.4 }), 0, 0, 0, false)); lamp.add(mesh(cone(.27, .2, 6), blk, 0, .28, 0)); lamp.add(mesh(cyl(.18, .18, .05, 6), blk, 0, -.2, 0));
    var sp = new T.Sprite(new T.SpriteMaterial({ map: glowTex("rgba(255,200,110,.6)", "rgba(255,170,80,.2)"), transparent: true, depthWrite: false, blending: T.AdditiveBlending, fog: false })); sp.scale.setScalar(.9); lamp.add(sp); return g; };
  K.sign = function (o) { o = o || {}; var g = new T.Group(), wm = mat("#a8703e", { map: woodTex() }); g.add(mesh(rbox(.16, 1.4, .16, .04), wm, 0, .7, 0)); g.add(mesh(rbox(1.3, .8, .1, .05), wm, 0, 1.3, 0));
    if (o.text || o.icon) { var t = canvasTex(256, 160, function (c) { c.fillStyle = "#5a3418"; c.font = "bold " + (o.icon ? 110 : 54) + "px system-ui"; c.textAlign = "center"; c.textBaseline = "middle"; c.fillText(o.icon || o.text, 128, 84); }); var pl = new T.Mesh(new T.PlaneGeometry(1.15, .7), new T.MeshStandardMaterial({ map: t, transparent: true })); pl.position.set(0, 1.3, .06); g.add(pl); } return g; };
  K.water = function (o) { o = o || {}; var g = new T.Group(), w = o.w || 10, d = o.d || 6; var sh = new T.Shape(); sh.absellipse(0, 0, w / 2, d / 2, 0, TAU); var m = new T.Mesh(new T.ShapeGeometry(sh, 48), new T.MeshStandardMaterial({ color: col(o.color || "#4fa7e0"), roughness: .08, metalness: .1, transparent: true, opacity: .92 })); m.rotation.x = -Math.PI / 2; m.position.y = .04; m.receiveShadow = true; g.add(m);
    var edge = new T.Mesh(new T.ShapeGeometry(sh, 48), mat("#d9c79a")); edge.rotation.x = -Math.PI / 2; edge.position.y = .02; edge.scale.setScalar(1.08); g.add(edge); return g; };
  K.mountains = function (o) { o = o || {}; var g = new T.Group(), r = rng(o.seed || 3), n = o.count || 9, dist = o.distance || 70; for (var i = 0; i < n; i++) { var a = (i / (n - 1) - .5) * Math.PI * .9 + Math.PI, h = 14 + r() * 16, m = mesh(cone(10 + r() * 8, h, 7), mat(i % 2 ? "#7d9cb8" : "#8fb0c8", { flat: true }), Math.sin(a) * dist, h / 2 - 1, Math.cos(a) * dist, false); m.receiveShadow = false; g.add(m); var cap2 = mesh(cone(3.2, 4, 7), mat("#f4f7fa", { flat: true }), m.position.x, h - 2.2, m.position.z, false); cap2.scale.setScalar((10 + 8) / 18); g.add(cap2); } return g; };
  K.house = function (o) { o = o || {}; var g = new T.Group(), w = o.w || 4, d = o.d || 4, h = o.h || 2.8; g.add(mesh(rbox(w, h, d, .1), mat(o.color || "#f3e6cf", { rough: .9 }), 0, h / 2, 0)); var r = mesh(cone(Math.max(w, d) * .82, 1.8, 4), mat("#ffffff", { map: roofTex() }), 0, h + .9, 0); r.rotation.y = Math.PI / 4; g.add(r); g.add(mesh(rbox(1, 1.8, .1, .05), mat("#7a4a26", { map: woodTex() }), 0, .9, d / 2 + .02)); [-1, 1].forEach(function (s) { g.add(mesh(rbox(.8, .8, .08, .04), mat("#bfe3ff", { emissive: "#88c8ff", glow: .25, rough: .2 }), s * w * .3, h * .6, d / 2 + .03, false)); }); return g; };
  K.coin = function () { var g = new T.Group(), c = mesh(cyl(.35, .35, .1, 22), mat("#ffc533", { metal: .7, rough: .25, emissive: "#a8640a", glow: .25 }), 0, .8, 0); c.rotation.x = Math.PI / 2; g.add(c); return g; };
  K.counter = function (o) { o = o || {}; var g = new T.Group(), w = o.w || 2.4; g.add(mesh(rbox(w, 1, .9, .08), mat(o.color || "#b8844f", { map: woodTex() }), 0, .5, 0)); g.add(mesh(rbox(w + .2, .1, 1.05, .04), mat(o.top || "#f3e6cf"), 0, 1.03, 0)); return g; };

  // Scatter props around (decor): kind fn, count, area {x0,z0,x1,z1}, avoid fn(x,z)->bool
  W.scatter = function (make, n, area, o) { o = o || {}; var r = rng(o.seed || 21), out = []; for (var i = 0; i < n; i++) { var x = area[0] + r() * (area[2] - area[0]), z = area[1] + r() * (area[3] - area[1]); if (o.avoid && o.avoid(x, z)) continue; out.push(this.add(make(i, r), { pos: [x, z], rot: r() * 360, scale: (o.scale || 1) * (.8 + r() * .4), solid: o.solid })); } return out; };

  /* ---------- asset library: real CC0 models, sounds and textures, inlined by Sailor when the game names them ---------- */
  var LIB = root.__SAILOR_ASSETS__ || { models: {}, sounds: {}, textures: {}, images: {}, meta: {} }, ADD = root.THREE_ADDONS || null, GL = {}, PEND = new Set(), ERRORS = [];
  LIB.images = LIB.images || {}; LIB.meta = LIB.meta || {};
  function trackAsset(promise) {
    PEND.add(promise); promise.then(function () { PEND.delete(promise); }, function (e) { PEND.delete(promise); ERRORS.push(e.message); }); return promise;
  }
  function b64(s) { var b = atob(s), u = new Uint8Array(b.length); for (var i = 0; i < b.length; i++) u[i] = b.charCodeAt(i); return u.buffer; }
  function gltf(id) {
    if (GL[id]) return GL[id];
    if (!LIB.models[id] || !ADD) return Promise.reject(new Error("Studio asset not available: " + id));
    return (GL[id] = new Promise(function (res, rej) { new ADD.GLTFLoader().parse(b64(LIB.models[id]), "", res, rej); }));
  }
  function findClip(actions, name) {
    if (!name) return null; if (actions[name]) return actions[name]; var n = String(name).toLowerCase(), k = Object.keys(actions);
    for (var i = 0; i < k.length; i++) if (k[i].toLowerCase() === n) return actions[k[i]];
    for (i = 0; i < k.length; i++) if (k[i].toLowerCase().indexOf(n) >= 0) return actions[k[i]];
    return null;
  }
  // Studio.model(id, { height, size, scale, anim, tint }) -> THREE.Group right away; the mesh streams in (g.ready).
  function model(id, o) {
    o = o || {}; var g = new T.Group(), cur = null, onceDone = null; g.name = id; g.actions = {}; g.anims = []; g.mixer = null; g.__studioAsset = true;
    function clearOnce() { if (onceDone && g.mixer) g.mixer.removeEventListener("finished", onceDone); onceDone = null; }
    g.play = function (name, fade) {
      g._want = name; if (!g.mixer) return g; var a = findClip(g.actions, name); if (!a || a === cur) return g;
      clearOnce(); var f = fade == null ? .2 : fade; a.reset(); a.setLoop(T.LoopRepeat); a.clampWhenFinished = true; a.fadeIn(f).play(); if (cur) cur.fadeOut(f); cur = a; return g;
    };
    g.once = function (name, then) { var a = findClip(g.actions, name); if (!a) return g; clearOnce(); var back = then || g._want; a.reset(); a.setLoop(T.LoopOnce); a.clampWhenFinished = true; a.fadeIn(.1).play(); if (cur && cur !== a) cur.fadeOut(.1); var prev = cur; cur = a;
      onceDone = function (e) { if (e.action !== a) return; clearOnce(); cur = null; g.play(back || (prev && prev.getClip().name)); }; g.mixer.addEventListener("finished", onceDone); return g; };
    g.dispose = function () {
      g._disposed = true; clearOnce();
      if (g._actorTick && g._assetWorld) { var i = g._assetWorld.updaters.indexOf(g._actorTick); if (i >= 0) g._assetWorld.updaters.splice(i, 1); }
      if (g._assetWorld) { var at = g._assetWorld.assetModels.indexOf(g); if (at >= 0) g._assetWorld.assetModels.splice(at, 1); }
      if (g.mixer) { g.mixer.stopAllAction(); g.mixer.uncacheRoot(g.mixer.getRoot()); }
      if (g._collider && g._assetWorld) { var j = g._assetWorld.solids.indexOf(g._collider); if (j >= 0) g._assetWorld.solids.splice(j, 1); }
      g.removeFromParent(); return g;
    };
    g.ready = gltf(id).then(function (gl) {
      var s = ADD.SkeletonUtils.clone(gl.scene);
      if (g._disposed) return g;
      s.traverse(function (m) { if (m.isMesh) { m.castShadow = true; m.receiveShadow = true; if (o.tint && m.material) { m.material = m.material.clone(); m.material.color = col(o.tint); } } });
      var bx = new T.Box3().setFromObject(s), sz = bx.getSize(new T.Vector3()), k = 1;
      if (o.height && sz.y > 0) k = o.height / sz.y; else if (o.size) k = o.size / Math.max(sz.x, sz.y, sz.z, 1e-3);
      k *= o.scale || 1; s.scale.multiplyScalar(k);
      if (o.center !== false) { var c = bx.getCenter(new T.Vector3()); s.position.set(-c.x * k, -bx.min.y * k, -c.z * k); }
      g.add(s);
      if (gl.animations && gl.animations.length) {
        g.mixer = new T.AnimationMixer(s); gl.animations.forEach(function (cl) { g.actions[cl.name] = g.mixer.clipAction(cl); }); g.anims = Object.keys(g.actions);
        var want = g._want || o.anim || (findClip(g.actions, "idle") ? "idle" : g.anims[0]); g._want = null; g.play(want);
      }
      return g;
    });
    trackAsset(g.ready); return g;
  }
  function tickAssets(world, dt) {
    // motion cadence: animate characters "on twos" (stepped fps) while camera and physics stay smooth
    var fps = world.dna && world.dna.motion.fps, step = 0; world._stepped = false;
    if (fps) { world._stepAcc = (world._stepAcc || 0) + dt; var q = 1 / fps; if (world._stepAcc >= q - 1e-6) { step = q; world._stepAcc = Math.min(q, world._stepAcc - q); world._stepped = true; } }
    for (var i = world.assetModels.length - 1; i >= 0; i--) {
      var g = world.assetModels[i], parent = g;
      while (parent && parent !== world.scene) parent = parent.parent;
      if (!parent || g._disposed || g._assetWorld !== world) { world.assetModels.splice(i, 1); continue; }
      if (g.mixer) { if (fps) { if (step) g.mixer.update(step); } else g.mixer.update(dt); }
    }
  }
  var SND = {};
  function syncSound() {
    var settings = root.Feel && Feel.settings, muted = document.hidden || (root.Kit && !Kit.soundOn()) || (settings && settings.muted);
    Object.keys(SND).forEach(function (id) { SND[id].forEach(function (a) {
      a.muted = !!muted; a.volume = Math.min(1, Math.max(0, a._volume * (settings ? settings.sfx : 1)));
      if (document.hidden && !a.paused) { a._resumeLoop = a.loop; a.pause(); }
      else if (!document.hidden && a._resumeLoop) { a._resumeLoop = false; var p = a.play(); if (p && p.catch) p.catch(function () {}); }
    }); });
  }
  if (root.Kit) { var setSound = Kit.setSound; Kit.setSound = function (v) { setSound(v); syncSound(); }; }
  if (root.Feel) { var applySettings = Feel.applySettings; Feel.applySettings = function () { applySettings(); syncSound(); }; }
  document.addEventListener("visibilitychange", syncSound);
  function sound(id, o) {
    o = o || {}; if (!LIB.sounds[id] || document.hidden || (root.Kit && !Kit.soundOn()) || (root.Feel && Feel.settings.sfx <= 0)) return null;
    try { var pool = SND[id] || (SND[id] = []), a = null; for (var i = 0; i < pool.length; i++) if (pool[i].paused || pool[i].ended) { a = pool[i]; break; }
      if (!a) { if (pool.length >= 6) a = pool[0]; else { a = new Audio("data:audio/ogg;base64," + LIB.sounds[id]); pool.push(a); } }
      a._volume = o.volume == null ? .8 : o.volume; a.loop = !!o.loop; a._resumeLoop = false; a.playbackRate = Math.min(4, Math.max(.25, o.rate || 1)); a.currentTime = 0; syncSound(); var p = a.play(); if (p && p.catch) p.catch(function () {}); return a;
    } catch (_) { return null; }
  }
  var TXC = {};
  function texture(id, o) {
    o = o || {}; if (!LIB.textures[id]) return null; var key = id + "|" + (o.repeat || "");
    if (TXC[key]) return TXC[key];
    var meta = LIB.meta[id] || {}, resolve, reject;
    var ready = new Promise(function (a, b) { resolve = a; reject = b; });
    var t = new T.TextureLoader().load("data:" + (meta.mime || "image/jpeg") + ";base64," + LIB.textures[id], function () { resolve(t); }, undefined, function () { reject(new Error("Texture failed: " + id)); });
    t.ready = trackAsset(ready); t.colorSpace = meta.role && meta.role !== "color" ? T.NoColorSpace : T.SRGBColorSpace; t.anisotropy = 4;
    if (o.repeat) { t.wrapS = t.wrapT = T.RepeatWrapping; t.repeat.set(Array.isArray(o.repeat) ? o.repeat[0] : o.repeat, Array.isArray(o.repeat) ? o.repeat[1] : o.repeat); }
    return (TXC[key] = t);
  }
  function material(id, o) {
    o = o || {}; var maps = (LIB.meta[id] || {}).maps || {}, m = new T.MeshStandardMaterial({ map: texture(id, o), roughness: o.roughness == null ? 1 : o.roughness, metalness: o.metalness || 0 });
    if (maps.normal) m.normalMap = texture(maps.normal, o);
    if (maps.roughness) m.roughnessMap = texture(maps.roughness, o);
    if (maps.metalness) { m.metalnessMap = texture(maps.metalness, o); m.metalness = o.metalness == null ? 1 : o.metalness; }
    return m;
  }
  var IMAGES = {};
  function image(id) {
    if (IMAGES[id]) return IMAGES[id]; if (!LIB.images[id]) return null;
    var img = new Image();
    img.ready = trackAsset(new Promise(function (resolve, reject) { img.onload = function () { resolve(img); }; img.onerror = function () { reject(new Error("Image failed: " + id)); }; }));
    img.src = "data:" + ((LIB.meta[id] || {}).mime || "image/png") + ";base64," + LIB.images[id]; return (IMAGES[id] = img);
  }
  W.model = function (id, o) { o = o || {}; var g = model(id, o); this.add(g, { pos: o.pos, rot: o.rot, solid: typeof o.solid === "number" ? o.solid : false }); if (o.solid === true) { var self = this; g.ready.then(function () {
    if (g._disposed) return; g.updateMatrixWorld(true); var b = new T.Box3().setFromObject(g); g._collider = { x0: b.min.x, x1: b.max.x, z0: b.min.z, z1: b.max.z }; self.solids.push(g._collider);
  }).catch(function () {}); } return g; };
  // An animated library character that behaves like W.character: works with W.player, W.walkTo, bubbles and mounts,
  // and switches idle / walk / run clips from its real movement speed (override with a.busy = true while playing a.once).
  W.actor = function (id, o) {
    o = o || {}; var g = this.model(id, o), last = new T.Vector3(), sp = 0, cl = o.clips || {}, mode = "";
    g.node = g; g.last = last; g.radius = o.radius || .4; last.copy(g.position);
    var self = this; g._actorTick = function (dt) {
      if (!g.parent || g._disposed) { var i = self.updaters.indexOf(g._actorTick); if (i >= 0) self.updaters.splice(i, 1); return; }
      if (!g.mixer) { last.copy(g.position); return; }
      var dx = g.position.x - last.x, dz = g.position.z - last.z; last.copy(g.position);
      sp = damp(sp, dt > 0 ? Math.min(12, Math.sqrt(dx * dx + dz * dz) / dt) : 0, 10, dt); g.speed = sp;
      if (g.busy) return; var m = sp > (o.runAt || 3.6) ? (cl.run || "run") : sp > .35 ? (cl.walk || "walk") : (cl.idle || "idle");
      if (m !== mode) { mode = m; g.play(m); }
    }; this.updaters.push(g._actorTick);
    return g;
  };
  var assets = {
    has: function (id) { return !!(LIB.models[id] || LIB.sounds[id] || LIB.textures[id] || LIB.images[id]); },
    list: function () { return { models: Object.keys(LIB.models), sounds: Object.keys(LIB.sounds), textures: Object.keys(LIB.textures), images: Object.keys(LIB.images) }; },
    ready: function () { return Promise.all(Array.from(PEND)); },
    pending: function () { return PEND.size; },
    errors: function () { return ERRORS.slice(); }
  };

  /* ---------- Visual DNA: one parametric pipeline for any art direction ----------
     5 axes: lighting (pbr|cel|wrap|flat), outline (none|hull|ink|sketch), color (palette lock, split tone,
     posterize, LUT-like grading), surface (grain, halftone, dither, paper, scanlines, chroma, pixel, vignette),
     motion (stepped animation fps, stop-motion jitter). Any style is a point in this space. */
  var DNA_DEFAULT = {
    lighting: { model: "pbr", bands: 3, softness: 0.08, exposure: null, tone: "aces", ao: 0.5 },
    outline: { mode: "none", width: 0.03, color: "#16181b", threshold: 0.6, jitter: 0 },
    color: { palette: [], lock: 0, shadow: null, highlight: null, split: 0, saturation: 1, contrast: 1, brightness: 0, posterize: 0, mood: null, grade: null, warmth: 0, lift: null, gamma: null, gain: null, lut: null },
    surface: { grain: 0, halftone: 0, halftoneSize: 6, dither: 0, paper: 0, scanlines: 0, chroma: 0, pixel: 1, vignette: 0 },
    motion: { fps: 0, jitter: 0 },
    glow: { bloom: 0, threshold: 1, radius: 1 }
  };
  var STYLES = {
    store: { glow: { bloom: .55, threshold: .95 }, color: { grade: "warm", split: .18, shadow: "#3b4a7a", highlight: "#ffe4bc", saturation: 1.08 }, surface: { vignette: .18 } },
    cinematic: { lighting: { model: "pbr" }, color: { contrast: 1.08, saturation: 1.05, split: .25, shadow: "#1d3a52", highlight: "#ffd9a8" }, surface: { vignette: .35, grain: .04 } },
    "theatrical-noir": { lighting: { model: "cel", bands: 2, softness: .03 }, outline: { mode: "hull", width: .035, color: "#121417" }, color: { palette: ["#3d5a54", "#ff2a4b", "#16181b", "#b57758", "#f1d7c4"], lock: .55, split: .5, shadow: "#2e4a46", highlight: "#ff4a5e", contrast: 1.25, mood: "dusk" }, surface: { grain: .12, vignette: .45 } },
    anime: { lighting: { model: "cel", bands: 2, softness: .02 }, outline: { mode: "hull", width: .025, color: "#2a2230" }, color: { saturation: 1.15, contrast: 1.05, split: .2, shadow: "#5a5aa0", highlight: "#fff3e0" } },
    "comic-halftone": { lighting: { model: "cel", bands: 3 }, outline: { mode: "ink", threshold: .35, color: "#0d0d10" }, color: { saturation: 1.35, contrast: 1.2, posterize: 6 }, surface: { halftone: .6, halftoneSize: 5 }, motion: { fps: 12 } },
    watercolor: { lighting: { model: "wrap" }, outline: { mode: "sketch", threshold: .5, color: "#4a3a30", jitter: .6 }, color: { saturation: .8, contrast: .9, brightness: .05, posterize: 10 }, surface: { paper: .55, grain: .05, vignette: .2 } },
    claymation: { lighting: { model: "wrap" }, color: { saturation: 1.1, split: .2, shadow: "#3a2a28", highlight: "#ffe0b8" }, surface: { grain: .08, vignette: .3 }, motion: { fps: 12, jitter: .5 } },
    "retro-ps1": { lighting: { model: "flat" }, color: { posterize: 24, contrast: 1.1, saturation: .9 }, surface: { pixel: 3, dither: .5, vignette: .3 }, motion: { fps: 15 } },
    pixel: { lighting: { model: "cel", bands: 3 }, color: { posterize: 8, saturation: 1.2 }, surface: { pixel: 4, dither: .35 } },
    gameboy: { lighting: { model: "cel", bands: 4 }, color: { palette: ["#0f380f", "#306230", "#8bac0f", "#9bbc0f"], lock: 1 }, surface: { pixel: 4, dither: .4 }, motion: { fps: 20 } },
    "neon-synthwave": { lighting: { model: "pbr" }, outline: { mode: "ink", threshold: .4, color: "#ff3fd0" }, color: { saturation: 1.4, contrast: 1.2, split: .5, shadow: "#2a0a5a", highlight: "#38f0ff", mood: "neon" }, surface: { scanlines: .35, chroma: .6, vignette: .4, grain: .05 } },
    "paper-cutout": { lighting: { model: "flat" }, outline: { mode: "hull", width: .05, color: "#ffffff" }, color: { posterize: 8, saturation: 1.1 }, surface: { paper: .4 }, motion: { fps: 12 } },
    "woodblock": { lighting: { model: "cel", bands: 2 }, outline: { mode: "ink", threshold: .3, color: "#1e1a18", jitter: .3 }, color: { palette: ["#e9dcc0", "#b23a2a", "#2b4a6a", "#1e1a18", "#d9a441"], lock: .7, saturation: .85 }, surface: { paper: .6, grain: .08 } },
    noir: { lighting: { model: "cel", bands: 3 }, outline: { mode: "ink", threshold: .45 }, color: { saturation: 0, contrast: 1.45 }, surface: { grain: .18, vignette: .55 } },
    sketch: { lighting: { model: "flat" }, outline: { mode: "sketch", threshold: .3, color: "#222", jitter: 1 }, color: { saturation: .1, brightness: .15 }, surface: { paper: .7 }, motion: { fps: 8 } },
    "low-poly": { lighting: { model: "cel", bands: 4, softness: .15 }, color: { saturation: 1.1, contrast: 1.05 }, surface: { vignette: .2 } },
    horror: { lighting: { model: "pbr" }, color: { saturation: .45, contrast: 1.3, split: .4, shadow: "#0a1a14", highlight: "#c8d8a0", brightness: -.06, mood: "dungeon" }, surface: { grain: .22, vignette: .7, chroma: .3, pixel: 2 } }
  };
  var GRADES = { warm: { warmth: .45, gain: [1.04, 1, .95] }, cool: { warmth: -.45, lift: [0, .01, .03] }, "teal-orange": { warmth: .3, lift: [0, .03, .05], gain: [1.07, 1, .9] }, golden: { warmth: .6, gain: [1.08, 1.02, .86] },
    dusk: { lift: [.04, 0, .06], gain: [1.05, .94, .9] }, vibrant: { gain: [1.03, 1.03, 1.03], gamma: [.95, .95, .95] }, bleach: { lift: [.03, .03, .03], gamma: [1.1, 1.1, 1.1] }, night: { warmth: -.6, lift: [0, .01, .05], gain: [.85, .92, 1.08] }, filmic: { lift: [.02, .015, .01], gamma: [1.03, 1, .98] } };
  function v3arr(v, d) { return Array.isArray(v) && v.length === 3 && v.every(function (x) { return typeof x === "number" && isFinite(x); }) ? v.map(function (x) { return Math.min(3, Math.max(-1, x)); }) : d; }
  function clamp(v, a, b, d) { v = typeof v === "number" && isFinite(v) ? v : d; return Math.min(b, Math.max(a, v)); }
  function hex(v) { return typeof v === "string" && /^#?[0-9a-f]{3,8}$/i.test(v) ? (v[0] === "#" ? v : "#" + v) : null; }
  function mergeDNA(a, b) { var o = {}; Object.keys(DNA_DEFAULT).forEach(function (k) { o[k] = Object.assign({}, a[k] || {}, (b && b[k]) || {}); }); return o; }
  // normalize any partial/odd DNA (from Claude or a preset name) into safe values; never throws
  function style(dna) {
    var base = DNA_DEFAULT, from = null;
    if (typeof dna === "string") dna = { preset: dna };
    dna = dna && typeof dna === "object" ? dna : {};
    if (dna.preset && STYLES[dna.preset]) from = mergeDNA(base, STYLES[dna.preset]);
    var d = mergeDNA(from || base, dna), L = d.lighting, O = d.outline, C = d.color, S = d.surface, M = d.motion;
    L.model = ["pbr", "cel", "wrap", "flat"].indexOf(L.model) >= 0 ? L.model : "pbr";
    L.bands = Math.round(clamp(L.bands, 2, 8, 3)); L.softness = clamp(L.softness, 0, .5, .08);
    L.exposure = L.exposure == null ? null : clamp(L.exposure, .2, 3, 1); L.tone = ["aces", "neutral", "none"].indexOf(L.tone) >= 0 ? L.tone : "aces";
    O.mode = ["none", "hull", "ink", "sketch"].indexOf(O.mode) >= 0 ? O.mode : "none";
    O.width = clamp(O.width, .002, .2, .03); O.color = hex(O.color) || "#16181b"; O.threshold = clamp(O.threshold, .05, 1, .6); O.jitter = clamp(O.jitter, 0, 2, 0);
    C.palette = (Array.isArray(C.palette) ? C.palette : []).map(hex).filter(Boolean).slice(0, 8); C.lock = C.palette.length ? clamp(C.lock, 0, 1, 0) : 0;
    C.shadow = hex(C.shadow); C.highlight = hex(C.highlight); C.split = (C.shadow || C.highlight) ? clamp(C.split, 0, 1, .3) : 0;
    C.saturation = clamp(C.saturation, 0, 2.5, 1); C.contrast = clamp(C.contrast, .3, 2.5, 1); C.brightness = clamp(C.brightness, -.5, .5, 0);
    C.posterize = C.posterize ? Math.round(clamp(C.posterize, 2, 64, 0)) : 0; C.mood = C.mood && LOOKS[C.mood] ? C.mood : null;
    ["grain", "halftone", "dither", "paper", "scanlines", "chroma", "vignette"].forEach(function (k) { S[k] = clamp(S[k], 0, 1, 0); });
    S.halftoneSize = clamp(S.halftoneSize, 2, 24, 6); S.pixel = Math.round(clamp(S.pixel, 1, 8, 1));
    L.ao = clamp(L.ao, 0, 1, .5);
    var G = d.glow; G.bloom = clamp(G.bloom, 0, 3, 0); G.threshold = clamp(G.threshold, .1, 5, 1); G.radius = clamp(G.radius, .3, 3, 1);
    var GR = C.grade && GRADES[C.grade] ? GRADES[C.grade] : {}; C.grade = C.grade && GRADES[C.grade] ? C.grade : null;
    C.warmth = clamp(C.warmth != null && C.warmth !== 0 ? C.warmth : GR.warmth, -1, 1, 0);
    C.lift = v3arr(C.lift, GR.lift || [0, 0, 0]); C.gamma = v3arr(C.gamma, GR.gamma || [1, 1, 1]).map(function (x) { return Math.max(.2, x); }); C.gain = v3arr(C.gain, GR.gain || [1, 1, 1]);
    C.lut = typeof C.lut === "string" && C.lut ? C.lut : null;
    M.fps = M.fps ? Math.round(clamp(M.fps, 4, 60, 0)) : 0; M.jitter = clamp(M.jitter, 0, 2, 0);
    d.preset = dna.preset && STYLES[dna.preset] ? dna.preset : null; return d;
  }
  function graded(C) { return C.warmth !== 0 || !!C.lut || C.lift.some(function (x) { return x !== 0; }) || C.gamma.some(function (x) { return x !== 1; }) || C.gain.some(function (x) { return x !== 1; }); }
  function needsPost(d) { var C = d.color, S = d.surface; return d.glow.bloom > 0 || graded(C) || d.outline.mode === "ink" || d.outline.mode === "sketch" || C.lock > 0 || C.split > 0 || C.saturation !== 1 || C.contrast !== 1 || C.brightness !== 0 || C.posterize > 0 || S.grain || S.halftone || S.dither || S.paper || S.scanlines || S.chroma || S.vignette || S.pixel > 1; }
  var gradCache = {};
  function bandMap(n, soft) {
    var key = n + ":" + soft; if (gradCache[key]) return gradCache[key];
    var w = 256, data = new Uint8Array(w * 4);
    for (var i = 0; i < w; i++) { var x = i / (w - 1), b = Math.min(n - 1, Math.floor(x * n)), f = x * n - b, s = soft > 0 ? Math.min(1, Math.max(0, (f - (1 - soft)) / soft)) : 0, v = (b + s) / (n - 1); v = .5 + v * .6; var c = Math.round(Math.min(1, v) * 255); data[i * 4] = data[i * 4 + 1] = data[i * 4 + 2] = c; data[i * 4 + 3] = 255; }
    var t = new T.DataTexture(data, w, 1, T.RGBAFormat); t.minFilter = t.magFilter = T.LinearFilter; t.generateMipmaps = false; t.needsUpdate = true; return gradCache[key] = t;
  }
  var COPY = ["color", "map", "alphaMap", "emissive", "emissiveMap", "emissiveIntensity", "normalMap", "transparent", "opacity", "side", "alphaTest", "vertexColors", "depthWrite", "fog"];
  // Baked ambient occlusion: soft contact darkening, crevices and undersides baked once into vertex colors (free at runtime)
  function bakeAO(g, k, m) {
    if (!g || !g.attributes || !g.attributes.position || g.attributes.position.count > 60000) return false;
    var mats = Array.isArray(m) ? m : [m]; if (mats.some(function (x) { return !x || x.transparent || x.isShaderMaterial || x.isMeshBasicMaterial && x.fog === false; })) return false;
    if (g.attributes.color && !g.userData.aoBase && !mats.every(function (x) { return x.vertexColors; })) return false; // existing colors this material never used: leave alone
    if (g.userData.aoK === k) return true;
    var pos = g.attributes.position, nor = g.attributes.normal, n = pos.count, col = g.attributes.color;
    if (!g.userData.aoBase) { var base = new Float32Array(n * 3); if (col) for (var j = 0; j < n; j++) { base[j * 3] = col.getX(j); base[j * 3 + 1] = col.getY(j); base[j * 3 + 2] = col.getZ(j); } else base.fill(1); g.userData.aoBase = base; }
    if (!col || col.itemSize !== 3) { col = new T.BufferAttribute(new Float32Array(n * 3), 3); g.setAttribute("color", col); }
    g.computeBoundingBox(); var bb = g.boundingBox, hgt = Math.max(1e-3, bb.max.y - bb.min.y), cx = (bb.min.x + bb.max.x) / 2, cz = (bb.min.z + bb.max.z) / 2, rr = Math.max(1e-3, Math.hypot(bb.max.x - cx, bb.max.z - cz)), b = g.userData.aoBase;
    for (var i = 0; i < n; i++) {
      var y = (pos.getY(i) - bb.min.y) / hgt, ny = nor ? nor.getY(i) : 0, rad = Math.min(1, Math.hypot(pos.getX(i) - cx, pos.getZ(i) - cz) / rr);
      var foot = 1 - Math.min(1, y / .3); foot = foot * foot * (3 - 2 * foot);
      var occ = foot * .55 + Math.max(0, -ny) * .4 + (1 - rad) * (1 - y) * .2 - Math.max(0, ny) * y * .08;
      var a = Math.max(.32, Math.min(1.04, 1 - k * occ));
      col.setXYZ(i, b[i * 3] * a, b[i * 3 + 1] * a, b[i * 3 + 2] * a);
    }
    col.needsUpdate = true; g.userData.aoK = k; return true;
  }
  function restyleMaterial(orig, d) {
    if (!orig || orig.isShaderMaterial || orig.isPointsMaterial || orig.isSpriteMaterial || orig.isLineBasicMaterial || orig.userData.styleSkip) return orig;
    var L = d.lighting, m, key = L.model + ":" + L.bands + ":" + L.softness;
    orig._styled = orig._styled || {}; if (orig._styled[key]) return orig._styled[key];
    if (L.model === "pbr") return orig;
    if (L.model === "cel") m = new T.MeshToonMaterial({ gradientMap: bandMap(L.bands, L.softness) });
    else if (L.model === "wrap") m = new T.MeshLambertMaterial();
    else m = new T.MeshBasicMaterial();
    COPY.forEach(function (k) { if (orig[k] === undefined || m[k] === undefined) return; if (orig[k] && orig[k].isColor) m[k].copy(orig[k]); else m[k] = orig[k]; });
    if (m.isMeshBasicMaterial && orig.emissive && orig.emissiveIntensity > 0) m.color.lerp(orig.emissive, Math.min(1, orig.emissiveIntensity * .5));
    m.name = (orig.name || "") + "@" + L.model; m.userData.styledFrom = orig; return orig._styled[key] = m;
  }
  var hullMat = {};
  function outlineMaterial(d, skinned) {
    var O = d.outline, key = O.color + ":" + O.width + ":" + (skinned ? 1 : 0); if (hullMat[key]) return hullMat[key];
    var m = new T.MeshBasicMaterial({ color: col(O.color), side: T.BackSide, fog: true }); m.userData.styleSkip = true;
    m.onBeforeCompile = function (s) { s.uniforms.uW = { value: O.width }; s.vertexShader = "uniform float uW;\n" + s.vertexShader.replace("#include <begin_vertex>", "vec3 transformed = vec3( position ) + normalize( normal ) * uW;"); };
    m.customProgramCacheKey = function () { return "hull" + key; };
    return hullMat[key] = m;
  }
  // apply lighting + hull outline to every mesh, idempotently; new meshes get styled as they appear
  W._styleScene = function () {
    var d = this.dna; if (!d) return; var self = this, sig = this._dnaSig, hull = d.outline.mode === "hull";
    this.scene.traverse(function (o) {
      if (!o.isMesh || o === self.sky || o.userData.styleSkip || o.userData.isHull) return;
      if (o.userData.dnaSig === sig) return; o.userData.dnaSig = sig;
      if (!o.userData.origMat) o.userData.origMat = o.material;
      var om = o.userData.origMat; o.material = Array.isArray(om) ? om.map(function (m) { return restyleMaterial(m, d); }) : restyleMaterial(om, d);
      if (d.lighting.ao > 0 && o !== self.groundMesh && !o.userData.noAO && bakeAO(o.geometry, d.lighting.ao, o.material)) { var vc = function (m) { if (m.vertexColors) return m; m = m.clone(); m.vertexColors = true; m.needsUpdate = true; return m; }; o.material = Array.isArray(o.material) ? o.material.map(vc) : vc(o.material); }
      var h = o.userData.hull;
      if (hull && o !== self.groundMesh && o.geometry && o.geometry.attributes.normal && !(o.material && o.material.transparent)) {
        if (!h) { h = o.isSkinnedMesh ? new T.SkinnedMesh(o.geometry, outlineMaterial(d, true)) : new T.Mesh(o.geometry, outlineMaterial(d, false)); if (o.isSkinnedMesh) h.bind(o.skeleton, o.bindMatrix); h.userData.isHull = true; h.castShadow = false; h.receiveShadow = false; h.raycast = function () {}; o.add(h); o.userData.hull = h; }
        h.material = outlineMaterial(d, o.isSkinnedMesh); h.visible = true;
      } else if (h) h.visible = false;
    });
  };
  var POST_VS = "varying vec2 vUv; void main(){ vUv = uv; gl_Position = vec4(position.xy, 0., 1.); }";
  var POST_FS = [
    "uniform sampler2D tCol; uniform sampler2D tDep; uniform vec2 res; uniform float time; uniform float cnear; uniform float cfar;",
    "uniform vec3 pal[8]; uniform int palN; uniform float lock; uniform vec3 shTint; uniform vec3 hiTint; uniform float split;",
    "uniform float sat; uniform float con; uniform float bri; uniform float post; uniform int ink; uniform vec3 inkCol; uniform float inkTh; uniform float inkJit;",
    "uniform sampler2D tBloom; uniform float bloom; uniform vec3 lift; uniform vec3 gam; uniform vec3 gain; uniform float warmth; uniform sampler2D tLut; uniform float lutAmt;",
    "uniform float grain; uniform float halftone; uniform float htSize; uniform float dither; uniform float paper; uniform float scan; uniform float chroma; uniform float vign; uniform float stepT;",
    "varying vec2 vUv;",
    "float h21(vec2 p){ p = fract(p*vec2(123.34,456.21)); p += dot(p,p+45.32); return fract(p.x*p.y); }",
    "float noise(vec2 p){ vec2 i=floor(p), f=fract(p); f=f*f*(3.-2.*f); return mix(mix(h21(i),h21(i+vec2(1,0)),f.x),mix(h21(i+vec2(0,1)),h21(i+vec2(1,1)),f.x),f.y); }",
    "float lin(float z){ return (cnear*cfar)/(cfar - z*(cfar-cnear)); }",
    "float bayer(vec2 p){ vec2 q = mod(floor(p),4.); int x=int(q.x), y=int(q.y); int i = x + y*4; float m[16]; m[0]=0.;m[1]=8.;m[2]=2.;m[3]=10.;m[4]=12.;m[5]=4.;m[6]=14.;m[7]=6.;m[8]=3.;m[9]=11.;m[10]=1.;m[11]=9.;m[12]=15.;m[13]=7.;m[14]=13.;m[15]=5.; for(int k=0;k<16;k++){ if(k==i) return m[k]/16.-.5; } return 0.; }",
    "void main(){",
    "  vec2 uv = vUv; vec2 px = 1./res;",
    "  if (inkJit > 0.) uv += (vec2(noise(uv*40.+stepT), noise(uv*40.-stepT))-.5)*px*inkJit*2.;",
    "  vec3 c = texture2D(tCol, uv).rgb;",
    "  if (bloom > 0.) c += texture2D(tBloom, vUv).rgb * bloom;",
    "  #ifdef TONE_MAPPING\n  c = toneMapping(c);\n  #endif",
    "  if (chroma > 0.) { vec2 o = (uv-.5)*px*chroma*6.; vec3 cr = texture2D(tCol, uv+o).rgb, cb = texture2D(tCol, uv-o).rgb;\n  #ifdef TONE_MAPPING\n  cr = toneMapping(cr); cb = toneMapping(cb);\n  #endif\n  c.r = cr.r; c.b = cb.b; }",
    "  float l = dot(c, vec3(.2126,.7152,.0722));",
    "  if (split > 0.) { c = mix(c, c*mix(shTint, vec3(1.), smoothstep(0.,.5,l)), split*.8); c = mix(c, c + hiTint*.35*smoothstep(.5,1.,l), split); }",
    "  c += bri; c = (c-.5)*con+.5; l = dot(c, vec3(.2126,.7152,.0722)); c = mix(vec3(l), c, sat);",
    "  c = pow(max(c*gain + lift*(1.-c), 0.), 1./gam); c += warmth*vec3(.06,.012,-.06)*(.4+.6*(1.-l));",
    "  if (lutAmt > 0.) { vec3 q = clamp(c,0.,1.); float b = q.b*15.; float b0 = floor(b), b1 = min(b0+1.,15.); float y = (q.g*15.+.5)/16.;",
    "    vec3 l0 = texture2D(tLut, vec2((b0*16.+q.r*15.+.5)/256., y)).rgb, l1 = texture2D(tLut, vec2((b1*16.+q.r*15.+.5)/256., y)).rgb; c = mix(c, mix(l0,l1,fract(b)), lutAmt); }",
    "  if (dither > 0.) c += bayer(gl_FragCoord.xy) * dither * (post > 0. ? 1./post : .12);",
    "  if (post > 0.) c = floor(clamp(c,0.,1.)*post + .5)/post;",
    "  if (palN > 0 && lock > 0.) { vec3 best = pal[0]; float bd = 1e9; for (int i=0;i<8;i++){ if(i>=palN) break; vec3 d = c - pal[i]; float dd = dot(d*vec3(.3,.59,.11), d); if (dd<bd){bd=dd;best=pal[i];} } c = mix(c, best, lock); }",
    "  if (halftone > 0.) { float a = .785; mat2 r = mat2(cos(a),-sin(a),sin(a),cos(a)); vec2 g = r*gl_FragCoord.xy/htSize; vec2 cell = fract(g)-.5; float lum = dot(c, vec3(.299,.587,.114)); float rad = sqrt(1.-clamp(lum,0.,1.))*.62; float dotm = 1.-smoothstep(rad-.08, rad+.08, length(cell)); c = mix(c, c*(1.-dotm*.85), halftone); }",
    "  if (ink > 0) { float d0 = lin(texture2D(tDep, uv).x); float e = 0.;",
    "    float dx = lin(texture2D(tDep, uv+vec2(px.x,0)).x) - lin(texture2D(tDep, uv-vec2(px.x,0)).x); float dy = lin(texture2D(tDep, uv+vec2(0,px.y)).x) - lin(texture2D(tDep, uv-vec2(0,px.y)).x);",
    "    e = smoothstep(inkTh*.5, inkTh, length(vec2(dx,dy))/max(d0*.05,.001));",
    "    vec3 cx = texture2D(tCol, uv+vec2(px.x,0)).rgb - texture2D(tCol, uv-vec2(px.x,0)).rgb; vec3 cy = texture2D(tCol, uv+vec2(0,px.y)).rgb - texture2D(tCol, uv-vec2(0,px.y)).rgb; e = max(e, smoothstep(inkTh, inkTh*2.2, length(cx/(1.+cx))+length(cy/(1.+cy))));",
    "    if (ink == 2) e *= .55 + .45*noise(gl_FragCoord.xy*.35 + stepT);",
    "    c = mix(c, inkCol, clamp(e,0.,1.)); }",
    "  if (paper > 0.) { float n = noise(gl_FragCoord.xy*.08)*.6 + noise(gl_FragCoord.xy*.5)*.4; c *= mix(1., .86 + n*.22, paper); c = mix(c, c*vec3(1.,.97,.9)+.03, paper*.5); }",
    "  if (scan > 0.) c *= 1. - scan*.35*(.5+.5*sin(gl_FragCoord.y*3.14159));",
    "  if (grain > 0.) c += (h21(gl_FragCoord.xy + fract(time)*100.)-.5)*grain*.35;",
    "  if (vign > 0.) { vec2 q = vUv-.5; c *= 1. - vign*smoothstep(.25,.85,length(q)*1.3); }",
    "  gl_FragColor = vec4(clamp(c,0.,1.), 1.);",
    "  #include <colorspace_fragment>",
    "}"].join("\n");
  var BRIGHT_FS = "uniform sampler2D tCol; uniform vec2 px; uniform float th; varying vec2 vUv; vec3 s(vec2 o){ vec3 c = texture2D(tCol, vUv+o*px).rgb; float b = max(c.r,max(c.g,c.b)); float k = th*.5; float soft = clamp(b-th+k,0.,2.*k); soft = soft*soft/(4.*k+1e-4); return c*max(soft, b-th)/max(b,1e-4); } void main(){ gl_FragColor = vec4((s(vec2(-1,-1))+s(vec2(1,-1))+s(vec2(-1,1))+s(vec2(1,1)))*.25, 1.); }";
  var BLUR_FS = "uniform sampler2D tCol; uniform vec2 dir; varying vec2 vUv; void main(){ vec3 c = texture2D(tCol, vUv).rgb*.227; c += (texture2D(tCol, vUv+dir*1.385).rgb + texture2D(tCol, vUv-dir*1.385).rgb)*.316; c += (texture2D(tCol, vUv+dir*3.231).rgb + texture2D(tCol, vUv-dir*3.231).rgb)*.07; gl_FragColor = vec4(c, 1.); }";
  var BLACK_TEX = null;
  W._bloom = function () {
    var P = this._pp, r = this.renderer, G = this.dna.glow, w = Math.max(1, P.rt.width >> 2), h = Math.max(1, P.rt.height >> 2);
    if (!P.b1) { var o = { type: T.HalfFloatType, depthBuffer: false }; P.b1 = new T.WebGLRenderTarget(w, h, o); P.b2 = new T.WebGLRenderTarget(w, h, o);
      P.bright = new T.ShaderMaterial({ vertexShader: POST_VS, fragmentShader: BRIGHT_FS, depthTest: false, depthWrite: false, uniforms: { tCol: { value: null }, px: { value: new T.Vector2() }, th: { value: 1 } } });
      P.blur = new T.ShaderMaterial({ vertexShader: POST_VS, fragmentShader: BLUR_FS, depthTest: false, depthWrite: false, uniforms: { tCol: { value: null }, dir: { value: new T.Vector2() } } });
      P.bq = new T.Mesh(new T.PlaneGeometry(2, 2), P.bright); P.bq.frustumCulled = false; P.bs = new T.Scene(); P.bs.add(P.bq); }
    if (P.b1.width !== w || P.b1.height !== h) { P.b1.setSize(w, h); P.b2.setSize(w, h); }
    var pass = function (m, src, dst) { P.bq.material = m; m.uniforms.tCol.value = src.texture; r.setRenderTarget(dst); r.render(P.bs, P.cam); };
    P.bright.uniforms.px.value.set(1 / P.rt.width, 1 / P.rt.height); P.bright.uniforms.th.value = G.threshold; pass(P.bright, P.rt, P.b1);
    for (var i = 0; i < 2; i++) { var sp = (1 + i * 1.5) * G.radius; P.blur.uniforms.dir.value.set(sp / w, 0); pass(P.blur, P.b1, P.b2); P.blur.uniforms.dir.value.set(0, sp / h); pass(P.blur, P.b2, P.b1); }
    P.mat.uniforms.tBloom.value = P.b1.texture;
  };
  W._post = function () {
    var d = this.dna, r = this.renderer, P = this._pp, S = d.surface, O = d.outline, C = d.color, w = Math.max(1, this.canvas.width), h = Math.max(1, this.canvas.height);
    var pw = Math.max(1, Math.floor(w / S.pixel)), ph = Math.max(1, Math.floor(h / S.pixel));
    if (!P) {
      var rt = new T.WebGLRenderTarget(pw, ph, { type: T.HalfFloatType, depthBuffer: true }); rt.depthTexture = new T.DepthTexture(pw, ph); rt.depthTexture.type = T.UnsignedIntType;
      var pal = []; for (var i = 0; i < 8; i++) pal.push(new T.Vector3());
      var mat = new T.ShaderMaterial({ vertexShader: POST_VS, fragmentShader: POST_FS, depthTest: false, depthWrite: false, uniforms: {
        tCol: { value: rt.texture }, tDep: { value: rt.depthTexture }, res: { value: new T.Vector2(pw, ph) }, time: { value: 0 }, cnear: { value: .3 }, cfar: { value: 260 },
        pal: { value: pal }, palN: { value: 0 }, lock: { value: 0 }, shTint: { value: new T.Vector3(1, 1, 1) }, hiTint: { value: new T.Vector3() }, split: { value: 0 },
        sat: { value: 1 }, con: { value: 1 }, bri: { value: 0 }, post: { value: 0 }, ink: { value: 0 }, inkCol: { value: new T.Color() }, inkTh: { value: .5 }, inkJit: { value: 0 },
        tBloom: { value: null }, bloom: { value: 0 }, lift: { value: new T.Vector3() }, gam: { value: new T.Vector3(1, 1, 1) }, gain: { value: new T.Vector3(1, 1, 1) }, warmth: { value: 0 }, tLut: { value: null }, lutAmt: { value: 0 },
        grain: { value: 0 }, halftone: { value: 0 }, htSize: { value: 6 }, dither: { value: 0 }, paper: { value: 0 }, scan: { value: 0 }, chroma: { value: 0 }, vign: { value: 0 }, stepT: { value: 0 } } });
      var quad = new T.Mesh(new T.PlaneGeometry(2, 2), mat); quad.frustumCulled = false; var ps = new T.Scene(); ps.add(quad);
      P = this._pp = { rt: rt, mat: mat, scene: ps, cam: new T.OrthographicCamera(-1, 1, 1, -1, 0, 1) };
    }
    if (P.rt.width !== pw || P.rt.height !== ph) { P.rt.setSize(pw, ph); P.mat.uniforms.res.value.set(pw, ph); }
    var tex = P.rt.texture, f = S.pixel > 1 ? T.NearestFilter : T.LinearFilter; if (tex.magFilter !== f) { tex.magFilter = tex.minFilter = f; tex.needsUpdate = true; }
    var u = P.mat.uniforms, lin = function (hx, v) { var c = col(hx); return v.set(c.r, c.g, c.b); };
    u.palN.value = C.palette.length; C.palette.forEach(function (p, i) { var c = new T.Color(p); u.pal.value[i].set(c.r, c.g, c.b); }); u.lock.value = C.lock;
    if (C.shadow) lin(C.shadow, u.shTint.value).multiplyScalar(1.6).clampScalar(0, 1.4); else u.shTint.value.set(1, 1, 1);
    if (C.highlight) { var hc = new T.Color(C.highlight); u.hiTint.value.set(hc.r, hc.g, hc.b); } else u.hiTint.value.set(0, 0, 0);
    u.split.value = C.split; u.sat.value = C.saturation; u.con.value = C.contrast; u.bri.value = C.brightness; u.post.value = C.posterize;
    u.ink.value = O.mode === "ink" ? 1 : O.mode === "sketch" ? 2 : 0; u.inkCol.value.set(O.color); u.inkTh.value = O.threshold; u.inkJit.value = O.mode === "sketch" ? O.jitter : O.jitter * .5;
    u.grain.value = S.grain; u.halftone.value = S.halftone; u.htSize.value = S.halftoneSize / S.pixel; u.dither.value = S.dither; u.paper.value = S.paper; u.scan.value = S.scanlines; u.chroma.value = S.chroma; u.vign.value = S.vignette;
    var G = d.glow; u.bloom.value = G.bloom; u.lift.value.fromArray(C.lift); u.gam.value.fromArray(C.gamma); u.gain.value.fromArray(C.gain); u.warmth.value = C.warmth;
    if (!BLACK_TEX) { BLACK_TEX = new T.DataTexture(new Uint8Array([0, 0, 0, 255]), 1, 1); BLACK_TEX.needsUpdate = true; }
    if (!u.tBloom.value) u.tBloom.value = BLACK_TEX;
    if (C.lut && C.lut !== P.lutUrl) { P.lutUrl = C.lut; u.lutAmt.value = 0; u.tLut.value = BLACK_TEX; var img = new Image(); img.crossOrigin = "anonymous"; img.onload = function () { var t = new T.Texture(img); t.flipY = false; t.generateMipmaps = false; t.minFilter = t.magFilter = T.LinearFilter; t.colorSpace = T.NoColorSpace; t.needsUpdate = true; if (P.lutUrl === C.lut) { u.tLut.value = t; u.lutAmt.value = 1; } }; img.src = C.lut; }
    else if (!C.lut) { P.lutUrl = null; u.lutAmt.value = 0; if (!u.tLut.value) u.tLut.value = BLACK_TEX; }
    u.cnear.value = this.camera.near; u.cfar.value = this.camera.far;
  };
  // the single present path: style newly added meshes, then render straight or through the post stack
  W._present = function () {
    var r = this.renderer, d = this.dna;
    if (!d) { r.render(this.scene, this.camera); return; }
    this._styleScene();
    if (d.motion.jitter > 0 && this._stepped) { var j = d.motion.jitter * .0025; this.camera.rotation.z += (Math.random() - .5) * j; this.camera.position.x += (Math.random() - .5) * j * 4; }
    if (!this._postOn) { r.render(this.scene, this.camera); return; }
    var P = this._pp; P.mat.uniforms.time.value = this.time || 0; if (this._stepped) P.mat.uniforms.stepT.value = Math.floor((this.time || 0) * (d.motion.fps || 8)) * 1.37;
    r.setRenderTarget(P.rt); r.render(this.scene, this.camera);
    if (d.glow.bloom > 0) this._bloom(); r.setRenderTarget(null);
    r.render(P.scene, P.cam);
  };
  // world.setStyle('anime' | { preset, lighting, outline, color, surface, motion }) switches the whole art direction live
  W.setStyle = function (dna) {
    var d = this.dna = style(dna); this._dnaSig = (this._dnaSig || 0) + 1;
    if (d.color.mood) this.setMood(d.color.mood);
    var r = this.renderer; r.toneMapping = d.lighting.tone === "none" ? T.NoToneMapping : d.lighting.tone === "neutral" ? T.NeutralToneMapping : T.ACESFilmicToneMapping;
    if (d.lighting.exposure) r.toneMappingExposure = d.lighting.exposure;
    if (d.lighting.model === "flat" || d.lighting.model === "cel") { this.hemi.intensity = this.look.hemiI * (d.lighting.model === "flat" ? 1 : 1.1); }
    this._postOn = needsPost(d); if (this._postOn) this._post();
    this.stage.setAttribute("data-style", d.preset || "custom"); return this;
  };
  W.style = function () { return this.dna ? JSON.parse(JSON.stringify(this.dna)) : style({}); };
  World.styles = function () { return Object.keys(STYLES); };

  root.Studio = { World: World, style: style, STYLES: STYLES, kit: K, THREE: T, rng: rng, LOOKS: LOOKS, GROUNDS: GROUNDS, ICONS: ICONS, model: model, sound: sound, texture: texture, material: material, image: image, assets: assets, version: "1.4.0", GRADES: GRADES, bakeAO: bakeAO };
})(typeof window !== "undefined" ? window : this);
