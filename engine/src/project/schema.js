'use strict';
// GameProject v1 contract: a game is typed data (scenes, entities, components,
// rules, Style DNA, assets), never raw engine code. Adapters compile it.
const VERSION = 1;
const TARGETS = ['studio-web', 'godot-4'];
const PLATFORMS = ['web', 'android', 'ios', 'desktop'];
const DNA_PRESETS = ['store', 'toon', 'cel', 'pastel', 'noir', 'neon', 'realistic', 'pixel', 'lowpoly', 'watercolor'];
const COMPONENTS = {
  transform: { position: 'vec3', rotation: 'vec3?', scale: 'vec3?' },
  mesh: { asset: 'assetRef' },
  collider: { shape: ['box', 'ball', 'capsule', 'mesh', 'convex'], sensor: 'bool?' },
  body: { kind: ['dynamic', 'kinematic', 'static'], mass: 'num?' },
  player: { controller: ['third-person', 'top-down', 'side', 'vehicle', 'first-person'], speed: 'num?', jump: 'num?' },
  camera: { mode: ['follow', 'orbit', 'fixed', 'isometric', 'broadcast'], distance: 'num?' },
  pickup: { item: 'str', amount: 'num?' },
  health: { max: 'num' },
  trigger: { event: 'str', by: ['player', 'ball', undefined] },
  npc: { behaviour: ['idle', 'patrol', 'chase', 'flee', 'talk'] },
  light: { kind: ['sun', 'point', 'spot'], color: 'color?', intensity: 'num?' },
  audio: { asset: 'assetRef', loop: 'bool?' },
  spawner: { prefab: 'str', every: 'num' },
  prop: { kind: ['tree', 'bush', 'rock', 'flowers', 'house', 'barn', 'fence', 'lantern', 'sign', 'crate', 'barrel', 'hay', 'cart', 'water', 'stall'] },
  attack: { damage: 'num', range: 'num?', label: 'str?' },
  ball: { kick: 'num?', friction: 'num?' },
  ui: { widget: ['counter', 'bar', 'timer', 'minimap', 'joystick', 'button', 'text'], bind: 'str?' },
};
const WORLD = ['trees', 'rocks', 'bushes', 'flowers', 'mountains', 'water', 'seed', 'size'];
// Scene stadium: engine-built football ground (pitch, goals, nets, stands, crowd, LED boards, floodlights).
const STADIUM = ['sport', 'length', 'width', 'time', 'stripes', 'crowd', 'tiers', 'home', 'away', 'match'];
const ACTIONS = ['add', 'set', 'spawn', 'destroy', 'play', 'emit', 'win', 'lose', 'goto', 'shake', 'juice', 'buy', 'rewardAd', 'interstitial', 'openShop'];

const isNum = (v) => typeof v === 'number' && Number.isFinite(v);
const isVec3 = (v) => Array.isArray(v) && v.length === 3 && v.every(isNum);
const isColor = (v) => typeof v === 'string' && /^#[0-9a-f]{6}$/i.test(v);
const isId = (v) => typeof v === 'string' && /^[a-z][a-z0-9_-]{0,63}$/i.test(v);

function checkField(type, v, assets) {
  if (Array.isArray(type)) return type.includes(v);
  const opt = type.endsWith('?');
  const t = opt ? type.slice(0, -1) : type;
  if (v === undefined) return opt;
  switch (t) {
    case 'vec3': return isVec3(v);
    case 'num': return isNum(v);
    case 'bool': return typeof v === 'boolean';
    case 'str': return typeof v === 'string' && v.length > 0;
    case 'color': return isColor(v);
    case 'assetRef': return typeof v === 'string' && assets.has(v);
    default: return false;
  }
}

function validateGameProject(p) {
  const errors = [];
  const err = (path, msg) => errors.push(path + ': ' + msg);
  if (!p || typeof p !== 'object') return { ok: false, errors: ['project: must be an object'] };
  if (p.version !== VERSION) err('version', 'must be ' + VERSION);
  if (!isId(p.id)) err('id', 'must be a short identifier');
  if (typeof p.title !== 'string' || !p.title.trim()) err('title', 'required');
  if (!TARGETS.includes(p.engine)) err('engine', 'one of ' + TARGETS.join(', '));
  if (!Array.isArray(p.platforms) || !p.platforms.length || !p.platforms.every((x) => PLATFORMS.includes(x))) err('platforms', 'non-empty list of ' + PLATFORMS.join(', '));

  const dna = p.styleDna || {};
  if (dna.preset && !DNA_PRESETS.includes(dna.preset)) err('styleDna.preset', 'unknown preset');
  if (dna.palette && (!Array.isArray(dna.palette) || !dna.palette.every(isColor))) err('styleDna.palette', 'list of #rrggbb');
  for (const k of ['outline', 'bloom', 'ao']) if (dna[k] !== undefined && !(isNum(dna[k]) && dna[k] >= 0 && dna[k] <= 1)) err('styleDna.' + k, '0..1');

  const assets = new Set();
  for (const [i, a] of (p.assets || []).entries()) {
    const at = 'assets[' + i + ']';
    if (!a || !isId(a.id)) { err(at + '.id', 'identifier'); continue; }
    if (assets.has(a.id)) err(at + '.id', 'duplicate ' + a.id);
    assets.add(a.id);
    if (!['model', 'texture', 'sound', 'music', 'ui'].includes(a.kind)) err(at + '.kind', 'invalid');
    if (!a.source || !['library', 'generated', 'upload', 'foundry'].includes(a.source.type)) err(at + '.source', 'library|generated|upload|foundry');
    if (a.source && a.source.type === 'foundry') {
      if (a.kind !== 'model') err(at + '.kind', 'foundry assets are models');
      if (!['character', 'prop', 'vehicle', 'building'].includes(a.source.kind)) err(at + '.source.kind', 'character|prop|vehicle|building');
      if (typeof a.source.prompt !== 'string' || a.source.prompt.trim().length < 3 || a.source.prompt.length > 600) err(at + '.source.prompt', 'describe the model in 3-600 characters');
      if (a.source.fallback !== undefined && typeof a.source.fallback !== 'string') err(at + '.source.fallback', 'library model id');
    }
    if (a.source && a.source.type === 'generated' && !(a.license || a.source.provider)) err(at + '.source', 'generated assets need provider provenance');
    if (a.sha256 !== undefined && !/^[0-9a-f]{64}$/.test(a.sha256)) err(at + '.sha256', 'hex sha256');
  }

  const scenes = Array.isArray(p.scenes) ? p.scenes : [];
  if (!scenes.length) err('scenes', 'at least one scene');
  const sceneIds = new Set(scenes.map((s) => s && s.id));
  if (p.startScene && !sceneIds.has(p.startScene)) err('startScene', 'unknown scene');
  let players = 0;
  for (const [si, s] of scenes.entries()) {
    const sp = 'scenes[' + si + ']';
    if (!s || !isId(s.id)) { err(sp + '.id', 'identifier'); continue; }
    const ents = new Set();
    for (const [ei, e] of (s.entities || []).entries()) {
      const ep = sp + '.entities[' + ei + ']';
      if (!e || !isId(e.id)) { err(ep + '.id', 'identifier'); continue; }
      if (ents.has(e.id)) err(ep + '.id', 'duplicate ' + e.id);
      ents.add(e.id);
      for (const [name, data] of Object.entries(e.components || {})) {
        const shape = COMPONENTS[name];
        if (!shape) { err(ep + '.' + name, 'unknown component'); continue; }
        for (const [f, t] of Object.entries(shape)) if (!checkField(t, (data || {})[f], assets)) err(ep + '.' + name + '.' + f, 'invalid');
        for (const f of Object.keys(data || {})) if (!(f in shape)) err(ep + '.' + name + '.' + f, 'unknown field');
        if (name === 'player') players++;
      }
    }
    if (s.world !== undefined) {
      const w = s.world, wp = sp + '.world';
      if (!w || typeof w !== 'object') err(wp, 'object');
      else {
        for (const k of Object.keys(w)) if (!WORLD.includes(k)) err(wp + '.' + k, 'unknown field');
        for (const k of ['trees', 'rocks', 'bushes', 'flowers', 'seed', 'size']) if (w[k] !== undefined && !(isNum(w[k]) && w[k] >= 0 && w[k] <= 400)) err(wp + '.' + k, '0..400');
        if (w.mountains !== undefined && typeof w.mountains !== 'boolean') err(wp + '.mountains', 'bool');
        if (w.water !== undefined && !(Array.isArray(w.water) && w.water.every((x) => x && Array.isArray(x.at) && x.at.length === 2 && x.at.every(isNum)))) err(wp + '.water', 'list of {at:[x,z], w, d}');
      }
    }
    if (s.stadium !== undefined) {
      const st = s.stadium, tp = sp + '.stadium';
      if (!st || typeof st !== 'object') err(tp, 'object');
      else {
        for (const k of Object.keys(st)) if (!STADIUM.includes(k)) err(tp + '.' + k, 'unknown field');
        if (st.sport !== undefined && st.sport !== 'football') err(tp + '.sport', 'football');
        if (st.length !== undefined && !(isNum(st.length) && st.length >= 40 && st.length <= 120)) err(tp + '.length', '40..120 metres');
        if (st.width !== undefined && !(isNum(st.width) && st.width >= 25 && st.width <= 90)) err(tp + '.width', '25..90 metres');
        if (st.time !== undefined && !['day', 'dusk', 'night'].includes(st.time)) err(tp + '.time', 'day|dusk|night');
        if (st.stripes !== undefined && !['straight', 'checker', 'radial'].includes(st.stripes)) err(tp + '.stripes', 'straight|checker|radial');
        if (st.crowd !== undefined && !(isNum(st.crowd) && st.crowd >= 0 && st.crowd <= 1)) err(tp + '.crowd', '0..1');
        if (st.tiers !== undefined && !(Number.isInteger(st.tiers) && st.tiers >= 1 && st.tiers <= 3)) err(tp + '.tiers', '1..3');
        if (st.match !== undefined) {
          const m = st.match, mp = tp + '.match', F = /^[1-6](-[1-6]){1,4}$/;
          if (!m || typeof m !== 'object') err(mp, '{ formation, awayFormation, players, minutes, difficulty, control }');
          else {
            for (const k of Object.keys(m)) if (!['formation', 'awayFormation', 'players', 'minutes', 'difficulty', 'control', 'lobby'].includes(k)) err(mp + '.' + k, 'unknown field');
            for (const k of ['formation', 'awayFormation']) if (m[k] !== undefined && !(typeof m[k] === 'string' && F.test(m[k]))) err(mp + '.' + k, 'like "4-3-3"');
            if (m.players !== undefined && !(Number.isInteger(m.players) && m.players >= 3 && m.players <= 11)) err(mp + '.players', '3..11 per side');
            if (m.minutes !== undefined && !(isNum(m.minutes) && m.minutes >= 1 && m.minutes <= 20)) err(mp + '.minutes', '1..20 real minutes');
            if (m.difficulty !== undefined && !(isNum(m.difficulty) && m.difficulty >= 0 && m.difficulty <= 1)) err(mp + '.difficulty', '0..1');
            if (m.lobby !== undefined && typeof m.lobby !== 'boolean') err(mp + '.lobby', 'true|false');
            if (m.control !== undefined && !['human', 'ai'].includes(m.control)) err(mp + '.control', 'human|ai');
          }
        }
        for (const t of ['home', 'away']) if (st[t] !== undefined) {
          const tm = st[t];
          if (!tm || typeof tm !== 'object') { err(tp + '.' + t, '{ name, color, accent }'); continue; }
          for (const k of Object.keys(tm)) if (!['name', 'color', 'accent'].includes(k)) err(tp + '.' + t + '.' + k, 'unknown field');
          if (tm.color !== undefined && !isColor(tm.color)) err(tp + '.' + t + '.color', '#rrggbb');
          if (tm.accent !== undefined && !isColor(tm.accent)) err(tp + '.' + t + '.accent', '#rrggbb');
          if (tm.name !== undefined && !(typeof tm.name === 'string' && tm.name.length <= 24)) err(tp + '.' + t + '.name', 'up to 24 characters');
        }
      }
    }
    for (const [ri, r] of (s.rules || []).entries()) {
      const rp = sp + '.rules[' + ri + ']';
      if (!r || typeof r.when !== 'string') err(rp + '.when', 'event name required');
      if (!Array.isArray(r && r.do) || !r.do.length) { err(rp + '.do', 'non-empty action list'); continue; }
      for (const [ai, a] of r.do.entries()) {
        if (!a || !ACTIONS.includes(a.action)) err(rp + '.do[' + ai + ']', 'unknown action');
        if (a && a.action === 'goto' && !sceneIds.has(a.scene)) err(rp + '.do[' + ai + '].scene', 'unknown scene');
        if (a && a.action === 'buy' && !(typeof a.item === 'string' && /^[a-z0-9_-]{1,40}$/.test(a.item))) err(rp + '.do[' + ai + '].item', 'shop item id');
        if (a && a.action === 'rewardAd' && !(typeof a.event === 'string' && a.event)) err(rp + '.do[' + ai + '].event', 'event fired when the reward is earned');
        if (a && a.action === 'rewardAd' && a.failEvent !== undefined && !(typeof a.failEvent === 'string' && a.failEvent)) err(rp + '.do[' + ai + '].failEvent', 'event fired when no reward is earned');
        if (a && a.action === 'interstitial' && a.event !== undefined && !(typeof a.event === 'string' && a.event)) err(rp + '.do[' + ai + '].event', 'event fired after the break');
      }
    }
  }
  if (players > 1) err('scenes', 'only one player entity per project in v1');
  // Raw code is not part of the contract.
  if (JSON.stringify(p).match(/requestAnimationFrame|WebGLRenderer|<script/)) err('project', 'contains raw engine code; use components and rules');
  return { ok: errors.length === 0, errors };
}

module.exports = { VERSION, TARGETS, PLATFORMS, DNA_PRESETS, COMPONENTS, ACTIONS, WORLD, STADIUM, validateGameProject };
