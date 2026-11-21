'use strict';
// GameProject v1 -> Godot 4 project files (deterministic, no AI calls).
// Scenes become .tscn text, gameplay runs on the engine-owned runtime in library/godot/runtime
// (autoload "Sailor"), rules ship as res://data/project.json. Claude never writes Godot code.
const fs = require('fs');
const path = require('path');
const { validateGameProject } = require('./schema');

const RUNTIME_DIR = path.join(__dirname, '..', '..', 'library', 'godot', 'runtime');
const RUNTIME_FILES = ['sailor.gd', 'anim.gd', 'joystick.gd', 'player.gd', 'npc.gd', 'camera.gd', 'pickup.gd', 'trigger.gd', 'ball.gd', 'spawner.gd', 'scene_root.gd', 'touch_button.gd', 'gestures.gd', 'bridge.js', 'stadium.gd', 'football.gd', 'match.gd', 'footballer.gd', 'football_rules.gd', 'lobby.gd', 'pitch.gdshader', 'net.gdshader', 'crowd.gdshader', 'led.gdshader'];

// Per-preset look: sky top/horizon, ground, accent, tonemap exposure and glow.
const LOOKS = {
  store: { sky: '#5fb6ec', horizon: '#cdeaf7', ground: '#8ccf5c', accent: '#ff8a3d', exposure: 1.05, glow: 0.35 },
  toon: { sky: '#6cc3ff', horizon: '#e4f6ff', ground: '#7fd35a', accent: '#ff5f7a', exposure: 1.1, glow: 0.2 },
  cel: { sky: '#7cc6f2', horizon: '#f0f8ff', ground: '#9bd468', accent: '#f9c440', exposure: 1.0, glow: 0.15 },
  pastel: { sky: '#bcdcf5', horizon: '#fbe9f2', ground: '#cfe8b8', accent: '#f6a6c1', exposure: 1.1, glow: 0.3 },
  noir: { sky: '#2b2b2f', horizon: '#6a6a70', ground: '#3a3a3e', accent: '#e0e0e0', exposure: 0.9, glow: 0.1 },
  neon: { sky: '#120a2e', horizon: '#3a1466', ground: '#1b1238', accent: '#28f0ff', exposure: 1.0, glow: 0.9 },
  realistic: { sky: '#6fa8dc', horizon: '#d9e6ef', ground: '#6b8f45', accent: '#c8553d', exposure: 1.0, glow: 0.1 },
  pixel: { sky: '#5c94fc', horizon: '#a4c8ff', ground: '#4ca93d', accent: '#fcbc3c', exposure: 1.0, glow: 0.0 },
  lowpoly: { sky: '#79bde8', horizon: '#f3e2c4', ground: '#93c35e', accent: '#ef6f3c', exposure: 1.05, glow: 0.2 },
  watercolor: { sky: '#a9cfe6', horizon: '#f7efe1', ground: '#b6d39a', accent: '#d9735b', exposure: 1.1, glow: 0.25 },
};

const n = (v) => { const x = Math.round((+v || 0) * 10000) / 10000; return Number.isInteger(x) ? x + '.0' : String(x); };
const v3 = (a) => `Vector3(${n(a[0])}, ${n(a[1])}, ${n(a[2])})`;
const str = (s) => '"' + String(s).replace(/\\/g, '\\\\').replace(/"/g, '\\"').replace(/\n/g, '\\n') + '"';
const col = (hex, a = 1) => { const h = hex.replace('#', ''); return `Color(${[0, 2, 4].map((i) => n(parseInt(h.slice(i, i + 2), 16) / 255)).join(', ')}, ${n(a)})`; };
const safeName = (s) => String(s).replace(/[^A-Za-z0-9_-]/g, '_');
function rng(seed) { let s = (seed >>> 0) || 1; return () => { s ^= s << 13; s >>>= 0; s ^= s >> 17; s ^= s << 5; s >>>= 0; return s / 4294967296; }; }

/** Model height/extent from a GLB's POSITION accessor bounds (no deps). Returns [x,y,z] or null. */
function glbBounds(buf) {
  try {
    if (!buf || buf.length < 20 || buf.readUInt32LE(0) !== 0x46546c67) return null;
    const len = buf.readUInt32LE(12); const j = JSON.parse(buf.slice(20, 20 + len).toString('utf8'));
    const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
    for (const m of j.meshes || []) for (const pr of m.primitives || []) {
      const a = j.accessors && j.accessors[pr.attributes && pr.attributes.POSITION];
      if (a && a.min && a.max) for (let i = 0; i < 3; i++) { lo[i] = Math.min(lo[i], a.min[i]); hi[i] = Math.max(hi[i], a.max[i]); }
    }
    return lo[0] === Infinity ? null : hi.map((h, i) => +(h - lo[i]).toFixed(4));
  } catch (_) { return null; }
}

/** Library catalog lookup; returns { bytes, ext, size } or null. Never throws. */
function libraryResolver() {
  let lib = null;
  try { lib = require('../asset-library'); } catch (e) { return () => null; }
  return (asset) => {
    try {
      const c = lib.catalog();
      const ref = (asset.source && asset.source.ref) || asset.id;
      // Foundry (e.g. Tripo) models: generated once, vaulted, hydrated into the asset library before compiling.
      if (/^foundry\/[0-9a-f]{16}$/.test(String(ref))) {
        const g = lib.generatedModel && lib.generatedModel(ref);
        return g ? { bytes: g.bytes, ext: 'glb', size: glbBounds(g.bytes), rigged: g.rigged } : null;
      }
      const table = asset.kind === 'model' ? c.models : (asset.kind === 'sound' || asset.kind === 'music') ? c.sounds : asset.kind === 'texture' ? c.textures : null;
      const entry = table && table[ref];
      if (!entry || !entry.file) return null;
      const file = path.join(lib.DIR, entry.file);
      if (!fs.existsSync(file)) return null;
      return { bytes: fs.readFileSync(file), ext: path.extname(file).slice(1).toLowerCase(), size: entry.size };
    } catch (e) { return null; }
  };
}

// One .tscn writer: collects ext/sub resources with stable ids, then nodes.
class Scene {
  constructor() { this.ext = []; this.sub = []; this.nodes = []; this.extIds = new Map(); this.subIds = new Map(); }
  extRes(type, p) { const k = type + p; if (!this.extIds.has(k)) { const id = String(this.ext.length + 1) + '_' + type.toLowerCase(); this.extIds.set(k, id); this.ext.push(`[ext_resource type="${type}" path="${p}" id="${id}"]`); } return `ExtResource("${this.extIds.get(k)}")`; }
  subRes(type, props) {
    const body = Object.entries(props).filter(([, v]) => v !== undefined).map(([k, v]) => `${k} = ${v}`).join('\n');
    const k = type + '|' + body;
    if (!this.subIds.has(k)) { const sid = type + '_' + (this.sub.length + 1); this.subIds.set(k, sid); this.sub.push(`[sub_resource type="${type}" id="${sid}"]\n${body}`); }
    return `SubResource("${this.subIds.get(k)}")`;
  }
  mat(hex, extra = {}) { return this.subRes('StandardMaterial3D', { albedo_color: col(hex), roughness: '0.85', ...extra }); }
  node(name, type, parent, props = {}, instance) {
    const head = [`name=${str(name)}`]; if (type) head.push(`type="${type}"`); if (parent !== null) head.push(`parent=${str(parent)}`); if (instance) head.push(`instance=${instance}`);
    const body = Object.entries(props).filter(([, v]) => v !== undefined).map(([k, v]) => `${k} = ${v}`);
    this.nodes.push(`[node ${head.join(' ')}]` + (body.length ? '\n' + body.join('\n') : ''));
  }
  text() {
    const steps = this.ext.length + this.sub.length + 1;
    return [`[gd_scene load_steps=${steps} format=3]`, ...this.ext, ...this.sub, ...this.nodes].join('\n\n') + '\n';
  }
}

// Kit shapes built from primitives (used for props, world dressing and models with no file).
function addPrimitive(S, parent, kind, colors) {
  const M = (type, props, pos, hex, name) => S.node(name, 'MeshInstance3D', parent, { mesh: S.subRes(type, props), position: pos ? v3(pos) : undefined, 'surface_material_override/0': S.mat(hex) });
  switch (kind) {
    case 'tree': M('CylinderMesh', { top_radius: '0.15', bottom_radius: '0.2', height: '1.2' }, [0, 0.6, 0], '#8a5a34', 'Trunk'); M('SphereMesh', { radius: '0.9', height: '1.6' }, [0, 1.7, 0], '#4caf50', 'Leaves'); break;
    case 'pine': M('CylinderMesh', { top_radius: '0.12', bottom_radius: '0.18', height: '0.8' }, [0, 0.4, 0], '#7a4b2a', 'Trunk'); M('CylinderMesh', { top_radius: '0.0', bottom_radius: '0.9', height: '2.2' }, [0, 1.8, 0], '#2f8f4e', 'Cone'); break;
    case 'bush': M('SphereMesh', { radius: '0.55', height: '0.8' }, [0, 0.35, 0], '#5cb85c', 'Bush'); break;
    case 'rock': M('SphereMesh', { radius: '0.5', height: '0.6', radial_segments: '7', rings: '3' }, [0, 0.25, 0], '#9aa0a6', 'Rock'); break;
    case 'flowers': for (let i = 0; i < 5; i++) M('SphereMesh', { radius: '0.09', height: '0.18' }, [Math.cos(i * 1.3) * 0.4, 0.12, Math.sin(i * 1.3) * 0.4], ['#ff6b9a', '#ffd23f', '#ffffff', '#b388ff', '#ff8a3d'][i], 'Flower' + i); break;
    case 'house': case 'barn': case 'stall': M('BoxMesh', { size: 'Vector3(3, 2.2, 3)' }, [0, 1.1, 0], kind === 'barn' ? '#c0392b' : '#f3e2c4', 'Walls'); M('PrismMesh', { size: 'Vector3(3.4, 1.4, 3.4)' }, [0, 2.9, 0], kind === 'barn' ? '#7f2a1e' : '#c2553d', 'Roof'); break;
    case 'fence': M('BoxMesh', { size: 'Vector3(2, 0.12, 0.08)' }, [0, 0.55, 0], '#b07a45', 'Rail'); M('BoxMesh', { size: 'Vector3(0.12, 0.8, 0.12)' }, [-0.95, 0.4, 0], '#8a5a34', 'PostA'); M('BoxMesh', { size: 'Vector3(0.12, 0.8, 0.12)' }, [0.95, 0.4, 0], '#8a5a34', 'PostB'); break;
    case 'lantern': M('CylinderMesh', { top_radius: '0.05', bottom_radius: '0.05', height: '1.8' }, [0, 0.9, 0], '#333333', 'Pole'); M('SphereMesh', { radius: '0.18', height: '0.36' }, [0, 1.9, 0], '#ffe08a', 'Glow'); S.node('Light', 'OmniLight3D', parent, { position: v3([0, 1.9, 0]), light_color: col('#ffd27a'), omni_range: '5.0' }); break;
    case 'sign': M('BoxMesh', { size: 'Vector3(1, 0.6, 0.08)' }, [0, 1.1, 0], '#d9a066', 'Board'); M('BoxMesh', { size: 'Vector3(0.1, 1, 0.1)' }, [0, 0.5, 0], '#8a5a34', 'Post'); break;
    case 'crate': case 'hay': M('BoxMesh', { size: 'Vector3(1, 1, 1)' }, [0, 0.5, 0], kind === 'hay' ? '#e6c35c' : '#b5803f', 'Box'); break;
    case 'barrel': M('CylinderMesh', { top_radius: '0.4', bottom_radius: '0.4', height: '1' }, [0, 0.5, 0], '#9c6236', 'Barrel'); break;
    case 'cart': M('BoxMesh', { size: 'Vector3(1.6, 0.5, 1)' }, [0, 0.7, 0], '#b5803f', 'Bed'); M('CylinderMesh', { top_radius: '0.35', bottom_radius: '0.35', height: '0.1' }, [0.6, 0.35, 0.55], '#5a3a22', 'WheelA'); M('CylinderMesh', { top_radius: '0.35', bottom_radius: '0.35', height: '0.1' }, [-0.6, 0.35, 0.55], '#5a3a22', 'WheelB'); break;
    case 'water': M('PlaneMesh', { size: 'Vector2(4, 4)' }, [0, 0.03, 0], '#3fa9f5', 'Water'); break;
    case 'mountain': M('CylinderMesh', { top_radius: '0.0', bottom_radius: '8', height: '10', radial_segments: '6' }, [0, 5, 0], '#8d9fa8', 'Peak'); break;
    case 'player': case 'npc': M('CapsuleMesh', { radius: '0.4', height: '1.8' }, [0, 0.9, 0], colors[kind], 'Body'); M('SphereMesh', { radius: '0.09', height: '0.18' }, [0.15, 1.45, 0.35], '#1d2b3a', 'EyeL'); M('SphereMesh', { radius: '0.09', height: '0.18' }, [-0.15, 1.45, 0.35], '#1d2b3a', 'EyeR'); break;
    case 'coin': M('CylinderMesh', { top_radius: '0.35', bottom_radius: '0.35', height: '0.08' }, [0, 0.6, 0], '#ffcc33', 'Coin'); break;
    case 'football': M('SphereMesh', { radius: '0.11', height: '0.22', radial_segments: '20', rings: '10' }, null, '#f4f4f0', 'Ball'); M('SphereMesh', { radius: '0.112', height: '0.1', radial_segments: '10', rings: '3' }, null, '#1b1d22', 'Panels'); break;
    case 'ball': M('SphereMesh', { radius: '0.5', height: '1.0' }, null, '#ffffff', 'Ball'); break;
    default: M('BoxMesh', { size: 'Vector3(1, 1, 1)' }, [0, 0.5, 0], colors.accent, 'Box');
  }
}

function shapeFor(S, c, fallback) {
  const kind = (c.collider && c.collider.shape) || fallback;
  if (kind === 'football') return { res: S.subRes('SphereShape3D', { radius: '0.11' }), y: 0 };
  if (kind === 'ball') return { res: S.subRes('SphereShape3D', { radius: '0.5' }), y: fallback === 'ball' ? 0 : 0.5 };
  if (kind === 'capsule') return { res: S.subRes('CapsuleShape3D', { radius: '0.4', height: '1.8' }), y: 0.9 };
  if (kind === 'pickup') return { res: S.subRes('SphereShape3D', { radius: '0.7' }), y: 0.6 };
  return { res: S.subRes('BoxShape3D', { size: 'Vector3(1, 1, 1)' }), y: 0.5 };
}

function compileGodot(project, opts = {}) {
  const v = validateGameProject(project);
  if (!v.ok) throw new Error('Invalid GameProject: ' + v.errors.join('; '));
  const resolve = opts.resolveAsset || libraryResolver();
  const dna = project.styleDna || {};
  const look = { ...LOOKS[dna.preset || 'store'] };
  if (dna.palette) { [look.ground, look.sky, look.accent] = [dna.palette[0] || look.ground, dna.palette[1] || look.sky, dna.palette[2] || look.accent]; }
  if (typeof dna.bloom === 'number') look.glow = dna.bloom;
  const colors = { player: look.accent, npc: '#6c8cff', accent: look.accent };

  const files = {};
  const missing = [];
  const models = {}; const sounds = {};
  for (const a of project.assets || []) {
    const r = resolve(a);
    if (!r) { missing.push(a.id); continue; }
    if (a.kind === 'model') { const p = `res://assets/models/${safeName(a.id)}.${r.ext || 'glb'}`; files[p.slice(6)] = r.bytes; models[a.id] = { path: p, size: r.size, rigged: !!r.rigged }; }
    else if (a.kind === 'sound' || a.kind === 'music') { const p = `res://assets/sounds/${safeName(a.id)}.${r.ext || 'ogg'}`; files[p.slice(6)] = r.bytes; sounds[a.id] = p; }
  }

  if (project.scenes.some(s => s.stadium && s.stadium.match)) {
    for (const color of ['blue', 'red']) {
      const file = path.join(RUNTIME_DIR, '..', 'assets', `footballer-${color}.glb`);
      if (!fs.existsSync(file)) throw new Error('Football player models are not installed; run scripts/fetch-football.js');
      const bytes = fs.readFileSync(file);
      files[`sailor/footballer-${color}.glb`] = bytes;
      files[`sailor/footballer-${color}.kit`] = fs.readFileSync(path.join(RUNTIME_DIR, '..', 'assets', `footballer-${color}-kit.png`));
    }
  }
  const start = project.startScene || project.scenes[0].id;
  const data = { title: project.title, start, sounds, scenes: {} };
  for (const s of project.scenes) {
    const S = new Scene();
    S.node('Main', 'Node3D', null, { script: S.extRes('Script', 'res://sailor/scene_root.gd'), scene_id: str(s.id) });
    const ents = s.entities || [];
    // Environment: sky, tonemapping and glow from Style DNA; default sun when the scene has none.
    const st = s.stadium ? stadiumSpec(s.stadium) : null;
    const L = st ? { ...look, ...(st.time === 'night' ? NIGHT : st.time === 'dusk' ? DUSK : {}), ground: '#2b5e29' } : look;
    const sky = S.subRes('ProceduralSkyMaterial', { sky_top_color: col(L.sky), sky_horizon_color: col(L.horizon), ground_horizon_color: col(L.horizon), ground_bottom_color: col(L.ground) });
    const env = S.subRes('Environment', {
      background_mode: '2', sky: S.subRes('Sky', { sky_material: sky }), ambient_light_source: '2', ambient_light_color: col(L.horizon), ambient_light_energy: n(L.ambient || 0.35), fog_enabled: L.fog ? 'true' : undefined, fog_light_color: L.fog ? col(L.horizon) : undefined, fog_density: L.fog ? n(L.fog) : undefined,
      tonemap_mode: '3', tonemap_white: '6.0', tonemap_exposure: n(L.exposure * 0.85), glow_enabled: L.glow > 0 ? 'true' : 'false', glow_intensity: n(0.2 + L.glow * 0.5), glow_hdr_threshold: '1.2', glow_blend_mode: '1',
    });
    S.node('Environment', 'WorldEnvironment', '.', { environment: env });
    if (!ents.some((e) => e.components && e.components.light && e.components.light.kind === 'sun')) {
      const night = st && st.time === 'night';
      S.node('Sun', 'DirectionalLight3D', '.', { rotation: v3(st && st.time === 'dusk' ? [-0.35, 0.9, 0] : [-0.95, 0.6, 0]), light_color: L.sun ? col(L.sun) : undefined, light_energy: night ? '0.18' : '0.9', shadow_enabled: night ? 'false' : 'true' });
    }
    const size = Math.max((s.world && s.world.size) || 40, st ? st.length / 2 + 60 : 0);
    S.node('Ground', 'StaticBody3D', '.', {});
    S.node('Mesh', 'MeshInstance3D', 'Ground', { mesh: S.subRes('PlaneMesh', { size: `Vector2(${n(size * 2)}, ${n(size * 2)})` }), 'surface_material_override/0': S.mat(L.ground) });
    if (st) stadiumNodes(S, st);
    S.node('Shape', 'CollisionShape3D', 'Ground', { position: v3([0, -0.5, 0]), shape: S.subRes('BoxShape3D', { size: `Vector3(${n(size * 2)}, 1, ${n(size * 2)})` }) });

    dress(S, s.world, size, ents);
    const ui = [];
    let hasCamera = false;
    for (const e of ents) {
      const c = e.components || {};
      if (c.ui) ui.push({ widget: c.ui.widget, bind: c.ui.bind || e.id });
      const t = c.transform || { position: [0, 0, 0] };
      const place = { position: v3(t.position), rotation: t.rotation ? v3(t.rotation) : undefined, scale: t.scale ? v3(t.scale) : undefined };
      const name = e.id;
      if (c.camera) { hasCamera = true; S.node(name, 'Camera3D', '.', { ...place, script: S.extRes('Script', 'res://sailor/camera.gd'), mode: str(c.camera.mode), distance: c.camera.distance ? n(c.camera.distance) : undefined }); continue; }
      if (c.light && !c.mesh && !c.player && !c.npc) {
        const L = c.light; const type = L.kind === 'sun' ? 'DirectionalLight3D' : L.kind === 'spot' ? 'SpotLight3D' : 'OmniLight3D';
        S.node(name, type, '.', { ...place, rotation: L.kind === 'sun' && !t.rotation ? v3([-0.95, 0.6, 0]) : place.rotation, light_color: L.color ? col(L.color) : undefined, light_energy: L.intensity !== undefined ? n(L.intensity) : undefined, shadow_enabled: L.kind === 'sun' ? 'true' : undefined });
        continue;
      }
      let type = 'Node3D', script, props = {}, shape = null, prim = null;
      if (c.player) { type = 'CharacterBody3D'; script = 'player.gd'; shape = 'capsule'; prim = 'player'; props = { controller: str(c.player.controller), speed: c.player.speed !== undefined ? n(c.player.speed) : undefined, jump: c.player.jump !== undefined ? n(c.player.jump) : undefined }; }
      else if (c.npc) { type = 'CharacterBody3D'; script = 'npc.gd'; shape = 'capsule'; prim = 'npc'; props = { behaviour: str(c.npc.behaviour) }; }
      else if (c.ball && st) { type = 'RigidBody3D'; script = 'football.gd'; shape = 'football'; prim = 'football'; props = { mass: n((c.body && c.body.mass) || 0.43), physics_material_override: S.subRes('PhysicsMaterial', { friction: n(c.ball.friction !== undefined ? c.ball.friction : 0.5), bounce: '0.6' }), shot_power: c.ball.kick ? n(Math.min(40, Math.max(12, c.ball.kick * 4))) : undefined }; }
      else if (c.ball) { type = 'RigidBody3D'; script = 'ball.gd'; shape = 'ball'; prim = 'ball'; props = { mass: n((c.body && c.body.mass) || 0.45), physics_material_override: S.subRes('PhysicsMaterial', { friction: n(c.ball.friction !== undefined ? c.ball.friction : 0.6), bounce: '0.5' }), 'metadata/kick': n(c.ball.kick || 4) }; }
      else if (c.pickup) { type = 'Area3D'; script = 'pickup.gd'; shape = 'pickup'; prim = 'coin'; props = { item: str(c.pickup.item), amount: n(c.pickup.amount !== undefined ? c.pickup.amount : 1) }; }
      else if (c.trigger) { type = 'Area3D'; script = 'trigger.gd'; shape = 'box'; props = { event: str(c.trigger.event), by: str(c.trigger.by || 'player') }; }
      else if (c.spawner) { script = 'spawner.gd'; props = { prefab: str(c.spawner.prefab), every: n(c.spawner.every) }; }
      else if (c.collider && c.collider.sensor) { type = 'Area3D'; shape = 'box'; }
      else if (c.body) { type = c.body.kind === 'dynamic' ? 'RigidBody3D' : c.body.kind === 'kinematic' ? 'AnimatableBody3D' : 'StaticBody3D'; shape = 'box'; if (c.body.mass && c.body.kind === 'dynamic') props.mass = n(c.body.mass); }
      else if (c.collider || c.prop) { type = 'StaticBody3D'; shape = c.collider ? 'box' : null; }
      if (c.attack) { props.attack_damage = n(c.attack.damage); if (c.attack.range !== undefined) props.attack_range = n(c.attack.range); }
      if (c.health) props['metadata/max_health'] = n(c.health.max);
      S.node(name, type, '.', { ...place, script: script ? S.extRes('Script', 'res://sailor/' + script) : undefined, ...props });
      // Visual: imported model scaled from catalog bounds, else a kit primitive.
      const model = c.mesh && models[c.mesh.asset];
      if (model) {
        const sz = model.size; const want = (c.player || c.npc) ? 1.8 : 2;
        const k = sz ? want / Math.max(...((c.player || c.npc) ? [sz[1]] : sz), 0.01) : 1;
        S.node('Model', null, name, { scale: v3([k, k, k]), rotation: v3([0, 0, 0]) }, S.extRes('PackedScene', model.path));
      } else if (c.prop) {
        addPrimitive(S, name, c.prop.kind, colors);
      } else if (prim || c.mesh || c.body || c.collider) {
        addPrimitive(S, name, prim || 'box', colors);
      }
      if (shape) { const sh = shapeFor(S, c, shape); S.node('Shape', 'CollisionShape3D', name, { position: sh.y ? v3([0, sh.y, 0]) : undefined, shape: sh.res }); }
      if (c.light) S.node('Light', c.light.kind === 'spot' ? 'SpotLight3D' : 'OmniLight3D', name, { position: v3([0, 1.5, 0]), light_color: c.light.color ? col(c.light.color) : undefined, light_energy: c.light.intensity !== undefined ? n(c.light.intensity) : undefined });
      if (c.audio && sounds[c.audio.asset]) S.node('Audio', 'AudioStreamPlayer3D', name, { stream: S.extRes('AudioStream', sounds[c.audio.asset]), autoplay: 'true' });
    }
    if (st && !ents.some((e) => e.components && e.components.ball)) {
      S.node('MatchBall', 'RigidBody3D', '.', { position: v3([0, 0.11, 0]), script: S.extRes('Script', 'res://sailor/football.gd'), mass: '0.43', physics_material_override: S.subRes('PhysicsMaterial', { friction: '0.5', bounce: '0.6' }) });
      addPrimitive(S, 'MatchBall', 'football', colors);
      S.node('Shape', 'CollisionShape3D', 'MatchBall', { shape: S.subRes('SphereShape3D', { radius: '0.11' }) });
    }
    if (!hasCamera && st) { hasCamera = true; S.node('Camera', 'Camera3D', '.', { position: v3([0, 19, st.width / 2 + 28]), script: S.extRes('Script', 'res://sailor/camera.gd'), mode: str('broadcast') }); }
    if (!hasCamera) {
      const top = ents.find((e) => e.components && e.components.player);
      const mode = top && top.components.player.controller === 'top-down' ? 'isometric' : 'follow';
      S.node('Camera', 'Camera3D', '.', { position: v3([0, 7, 10]), script: S.extRes('Script', 'res://sailor/camera.gd'), mode: str(mode) });
    }
    data.scenes[s.id] = { rules: s.rules || [], ui };
    files[`scenes/${safeName(s.id)}.tscn`] = S.text();
  }

  for (const f of RUNTIME_FILES) files['sailor/' + f] = fs.readFileSync(path.join(RUNTIME_DIR, f), 'utf8');
  files['data/project.json'] = JSON.stringify(data, null, 1) + '\n';
  files['project.godot'] = projectGodot(project, start);
  files['export_presets.cfg'] = exportPresets();
  return { files, missing, scenes: project.scenes.map((s) => s.id) };
}

const NIGHT = { sky: '#0b1426', horizon: '#26324a', exposure: 1.15, glow: 0.55, ambient: 0.45, fog: 0.004, sun: '#9fb4ff' };
const DUSK = { sky: '#3c4f86', horizon: '#f0a36b', exposure: 1.05, glow: 0.45, ambient: 0.4, fog: 0.003, sun: '#ffb07a' };

function stadiumSpec(x) {
  const home = { name: 'Home', color: '#d91e2a', accent: '#ffffff', ...(x.home || {}) };
  const away = { name: 'Away', color: '#1d4fd8', accent: '#f5c518', ...(x.away || {}) };
  return { length: x.length || 105, width: x.width || 68, time: x.time || 'night', stripes: x.stripes || 'straight', crowd: x.crowd !== undefined ? x.crowd : 0.85, tiers: x.tiers || 2, home, away, match: x.match ? { formation: '4-3-3', awayFormation: '4-4-2', players: 11, minutes: 4, difficulty: 0.55, control: 'human', ...x.match } : null };
}

// Pitch is a shader on one plane (stripes, markings, wear); the stadium shell is built by the runtime.
function stadiumNodes(S, st) {
  const pat = { straight: 0, checker: 1, radial: 2 }[st.stripes];
  const w = st.length + 16, d = st.width + 16;
  const vec3c = (hex) => { const h = hex.replace('#', ''); return `Color(${[0, 2, 4].map((i) => n(parseInt(h.slice(i, i + 2), 16) / 255)).join(', ')}, 1.0)`; };
  const mat = S.subRes('ShaderMaterial', { shader: S.extRes('Shader', 'res://sailor/pitch.gdshader'), 'shader_parameter/size': `Vector2(${n(w)}, ${n(d)})`, 'shader_parameter/pitch': `Vector2(${n(st.length)}, ${n(st.width)})`, 'shader_parameter/stripes': String(Math.max(6, Math.round(st.length / 8.75))), 'shader_parameter/pattern': String(pat) });
  S.node('Pitch', 'MeshInstance3D', 'Ground', { position: v3([0, 0.01, 0]), mesh: S.subRes('PlaneMesh', { size: `Vector2(${n(w)}, ${n(d)})` }), 'surface_material_override/0': mat });
  S.node('Stadium', 'Node3D', '.', { script: S.extRes('Script', 'res://sailor/stadium.gd'), pitch_length: n(st.length), pitch_width: n(st.width), home_color: vec3c(st.home.color), away_color: vec3c(st.away.color), accent: vec3c(st.away.accent), crowd: n(st.crowd), tiers: String(st.tiers), night: st.time === 'night' ? 'true' : 'false' });
  // Full match: engine-owned teams, AI, keepers, contextual controls and clock (match.gd + footballer.gd).
  const m = st.match;
  if (m) S.node('Match', 'Node3D', '.', { script: S.extRes('Script', 'res://sailor/match.gd'), formation: str(m.formation), away_formation: str(m.awayFormation), per_side: String(m.players), minutes: n(m.minutes), difficulty: n(m.difficulty), human_team: m.control === 'ai' ? 'false' : 'true', lobby: m.lobby === false ? 'false' : 'true', home_name: str(String(st.home.name).slice(0, 3).toUpperCase()), away_name: str(String(st.away.name).slice(0, 3).toUpperCase()) });
}

function dress(S, w, size, ents) {
  if (!w) return;
  const r = rng(w.seed || 21);
  const clear = ents.map((e) => (e.components && e.components.transform && e.components.transform.position) || [0, 0, 0]);
  const spot = () => { for (let i = 0; i < 12; i++) { const x = (r() * 2 - 1) * size * 0.9, z = (r() * 2 - 1) * size * 0.9; if (clear.every((p) => Math.hypot(p[0] - x, p[2] - z) > 3)) return [x, 0, z]; } return null; };
  S.node('World', 'Node3D', '.', {});
  const scatter = (count, kind, solid) => {
    for (let i = 0; i < Math.min(count || 0, 400); i++) {
      const p = spot(); if (!p) continue;
      const k = kind === 'tree' && r() < 0.3 ? 'pine' : kind; const nm = `${kind}_${i}`; const s = 0.8 + r() * 0.5;
      S.node(nm, solid ? 'StaticBody3D' : 'Node3D', 'World', { position: v3(p), rotation: v3([0, r() * 6.283, 0]), scale: v3([s, s, s]) });
      addPrimitive(S, 'World/' + nm, k, {});
      if (solid) S.node('Shape', 'CollisionShape3D', 'World/' + nm, { position: v3([0, 1, 0]), shape: S.subRes('CylinderShape3D', { radius: '0.3', height: '2' }) });
    }
  };
  scatter(w.trees, 'tree', true); scatter(w.rocks, 'rock', false); scatter(w.bushes, 'bush', false); scatter(w.flowers, 'flowers', false);
  for (const [i, wt] of (w.water || []).entries()) { const nm = 'water_' + i; S.node(nm, 'Node3D', 'World', { position: v3([wt.at[0], 0, wt.at[1]]), scale: v3([(wt.w || 4) / 4, 1, (wt.d || 4) / 4]) }); addPrimitive(S, 'World/' + nm, 'water', {}); }
  if (w.mountains) for (let i = 0; i < 6; i++) { const a = (i / 6) * 6.283; const nm = 'mountain_' + i; S.node(nm, 'Node3D', 'World', { position: v3([Math.cos(a) * size * 1.3, 0, Math.sin(a) * size * 1.3]) }); addPrimitive(S, 'World/' + nm, 'mountain', {}); }
}

function projectGodot(project, start) {
  return `config_version=5

[application]
config/name=${str(project.title)}
run/main_scene="res://scenes/${safeName(start)}.tscn"
config/features=PackedStringArray("4.3")
boot_splash/show_image=false
boot_splash/bg_color=Color(0.0588, 0.1255, 0.1725, 1)
boot_splash/fullsize=false

[autoload]
Sailor="*res://sailor/sailor.gd"

[display]
window/size/viewport_width=1280
window/size/viewport_height=720
window/stretch/mode="canvas_items"
window/stretch/aspect="expand"
window/handheld/orientation=6

[input_devices]
pointing/emulate_mouse_from_touch=false

[rendering]
renderer/rendering_method="gl_compatibility"
renderer/rendering_method.mobile="gl_compatibility"
textures/vram_compression/import_etc2_astc=true
anti_aliasing/quality/msaa_3d=1
`;
}

function exportPresets() {
  return `[preset.0]

name="Web"
platform="Web"
runnable=true
export_filter="all_resources"
include_filter="data/*.json,sailor/*.js,sailor/*.kit"
exclude_filter=""
export_path="build/index.html"

[preset.0.options]

variant/extensions_support=false
variant/thread_support=false
vram_texture_compression/for_desktop=true
vram_texture_compression/for_mobile=true
html/export_icon=false
html/canvas_resize_policy=2
html/focus_canvas_on_start=true
progressive_web_app/enabled=false
`;
}

module.exports = { stadiumSpec, glbBounds, compileGodot, LOOKS, RUNTIME_FILES };
