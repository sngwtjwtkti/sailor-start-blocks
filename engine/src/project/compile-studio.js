'use strict';
// GameProject v1 -> Sailor Studio game code. Deterministic: no AI calls.
// Output uses only Studio/Kit APIs, so the assembly guard always accepts it.
const { validateGameProject } = require('./schema');

const J = (v) => JSON.stringify(v);

function compileStudio(project) {
  const v = validateGameProject(project);
  if (!v.ok) { const e = new Error('Invalid GameProject: ' + v.errors.join('; ')); e.errors = v.errors; throw e; }
  const assets = Object.fromEntries((project.assets || []).map((a) => [a.id, a]));
  const dna = project.styleDna || {};
  const start = project.startScene || project.scenes[0].id;
  const scenes = {};
  for (const s of project.scenes) {
    scenes[s.id] = {
      entities: (s.entities || []).map((e) => ({ id: e.id, c: e.components || {} })),
      rules: s.rules || [],
      world: s.world || null,
    };
  }
  // Only models with a real library or generated ref are loaded; others use the built-in kit shape.
  const modelRef = Object.fromEntries(Object.values(assets).filter((a) => a.kind === 'model' && a.source && a.source.type !== 'foundry' && a.source.ref !== null)
    .map((a) => [a.id, a.source.ref || a.id]));
  return `// == ${project.title}: compiled from GameProject v${project.version} ==
const DATA = ${J({ title: project.title, start, scenes, models: modelRef, dna })};
const app = document.getElementById("app");
const stage = document.createElement("div"); stage.className = "stage"; app.appendChild(stage);
let W = null, hero = null, state = { mode: "play", scene: DATA.start, vars: {} }, live = [];
const emit = (ev, ctx) => { (DATA.scenes[state.scene].rules || []).filter(r => r.when === ev).forEach(r => r.do.forEach(a => run(a, ctx))); };
function run(a, ctx) {
  const V = state.vars;
  switch (a.action) {
    case "add": V[a.var] = (V[a.var] || 0) + (a.value == null ? 1 : a.value); if (a.var === "coins" && W.setCoins) W.setCoins(V.coins); break;
    case "set": V[a.var] = a.value; break;
    case "destroy": { const t = live.find(x => x.id === (a.target || (ctx && ctx.id))); if (t) { W.scene.remove(t.node); t.gone = true; } break; }
    case "emit": emit(a.event, ctx); break;
    case "shake": W.shake(a.amount || .2); break;
    case "juice": if (ctx && ctx.node && W.juice) W.juice.collect(ctx.node); else W.shake(.1); break;
    case "play": if (a.asset && Studio.sound) Studio.sound(a.asset).play && Studio.sound(a.asset).play(); break;
    case "win": state.mode = "won"; W.toast(a.text || "You win!"); break;
    case "lose": state.mode = "lost"; W.toast(a.text || "Try again!"); setTimeout(() => load(state.scene), 1200); break;
    case "goto": load(a.scene); break;
    case "buy": if (window.SailorShop) SailorShop.buy(a.item).catch(() => W.toast("Purchase cancelled")); else W.toast("Shop opens in the published game"); break;
    case "openShop": openShop(); break;
    case "rewardAd": if (window.SailorAds && SailorAds.reward) SailorAds.reward({ placement: a.event, onReward: () => emit(a.event, ctx) }).then(ok => { if (ok === false) emit(a.failEvent || "ad.unavailable", ctx); }, () => emit(a.failEvent || "ad.unavailable", ctx)); else { W.toast("No ad available right now"); emit(a.failEvent || "ad.unavailable", ctx); } break;
    case "interstitial": { const done = () => { if (a.event) emit(a.event, ctx); }; if (window.SailorAds && SailorAds.interstitial) SailorAds.interstitial({ placement: a.event || "between" }).then(done, done); else done(); break; }
    case "spawn": { const src = DATA.scenes[state.scene].entities.find(e => e.id === a.prefab); if (src) place(Object.assign({}, src, { id: src.id + "_" + live.length }), a.at); break; }
  }
}
// Shop: items come only from the creator's saved catalog (SailorShop.items); ownership fires "shop.<item>.owned".
function openShop() {
  const S = window.SailorShop, items = S && S.items || [];
  if (!items.length) { W.toast("Shop coming soon"); return; }
  const box = document.createElement("div"); box.className = "st-shopsheet";
  box.style.cssText = "position:fixed;inset:auto 0 0 0;z-index:50;background:rgba(15,32,44,.96);color:#fff;border-radius:22px 22px 0 0;padding:18px 16px 26px;font:600 15px system-ui;display:grid;gap:10px";
  box.innerHTML = '<div style="display:flex;justify-content:space-between;align-items:center"><b style="font-size:18px">Shop</b><button data-x style="background:none;border:0;color:#fff;font-size:22px">×</button></div>';
  items.forEach(it => { const b = document.createElement("button"); b.style.cssText = "display:flex;justify-content:space-between;padding:14px 16px;border-radius:14px;border:0;background:#ffd24a;color:#3a2600;font:700 15px system-ui";
    b.textContent = it.name; const pr = document.createElement("span"); pr.textContent = S.has(it.id) && !it.consumable ? "Owned" : "$" + Number(it.price).toFixed(2); b.appendChild(pr);
    b.onclick = () => { if (S.has(it.id) && !it.consumable) return; S.buy(it.id).catch(() => {}); }; box.appendChild(b); });
  box.querySelector("[data-x]").onclick = () => box.remove(); document.body.appendChild(box);
}
let seen = {};
function watchShop() {
  const S = window.SailorShop; if (!S || watchShop.on) return; watchShop.on = true;
  const fire = (own) => Object.keys(own || {}).forEach(id => { if ((own[id] || 0) > (seen[id] || 0)) { seen[id] = own[id]; emit("shop." + id + ".owned"); } });
  S.onChange(fire); S.restore && S.restore();
}
function look(c) {
  if (c.mesh && DATA.models[c.mesh.asset] && Studio.model) { try { return Studio.model(DATA.models[c.mesh.asset], (c.player || c.npc) ? { height: 1.8 } : { size: c.mesh.size || 2 }); } catch (e) {} }
  const K = Studio.kit;
  if (c.prop && K[c.prop.kind]) return K[c.prop.kind]({});
  if (c.player || c.npc) return W.character({});
  if (c.pickup) return K.coin ? K.coin() : K.crate();
  return K.crate();
}
// Rigged models (library or generated) switch idle / walk / run clips from their real movement speed.
function animate(g) {
  let lx = g.position.x, lz = g.position.z, sp = 0, mode = "";
  W.updaters.push(dt => {
    if (!g.mixer || !dt) { lx = g.position.x; lz = g.position.z; return; }
    const v = Math.hypot(g.position.x - lx, g.position.z - lz) / dt; lx = g.position.x; lz = g.position.z;
    sp += (Math.min(12, v) - sp) * Math.min(1, dt * 10);
    const m = sp > 3.6 ? "run" : sp > .35 ? "walk" : "idle";
    if (m !== mode) { mode = m; g.play(m); }
  });
}
function place(e, at) {
  const c = e.c, p = at || (c.transform && c.transform.position) || [0, 0, 0];
  if (c.light) return;
  const obj = look(c), node = obj.node || obj;
  W.add(node, { pos: [p[0], p[2]], rot: c.transform && c.transform.rotation ? c.transform.rotation[1] : 0, solid: c.body && c.body.kind === "static" });
  const rec = { id: e.id, c, obj, node, hp: c.health ? c.health.max : 0, vx: 0, vz: 0 }; live.push(rec);
  if (c.player) { hero = obj; W.player(obj, { speed: c.player.speed || 5 }); }
  if ((c.player || c.npc) && node.__studioAsset) animate(node);
  return rec;
}
function dress(w) {
  if (!w) return; const K = Studio.kit, n = w.size || 60, h = n / 2 - 3, area = [-h, -h, h, h];
  const clear = (x, z) => Math.hypot(x, z) < 4 || (w.water || []).some(p => Math.hypot(x - p.at[0], z - p.at[1]) < Math.max(p.w || 10, p.d || 6) / 2 + 1);
  (w.water || []).forEach(p => W.add(K.water({ w: p.w || 10, d: p.d || 6 }), { pos: p.at }));
  if (w.mountains) W.scene.add(K.mountains({ seed: w.seed || 3 }));
  if (w.trees) W.scatter((i, r) => K.tree({ seed: i + 1, kind: r() < .3 ? "pine" : "round" }), w.trees, area, { avoid: clear, solid: true, seed: w.seed || 21 });
  if (w.rocks) W.scatter((i) => K.rock({ seed: i + 1 }), w.rocks, area, { avoid: clear, seed: (w.seed || 21) + 1 });
  if (w.bushes) W.scatter((i) => K.bush({ seed: i + 1 }), w.bushes, area, { avoid: clear, seed: (w.seed || 21) + 2 });
  if (w.flowers) W.scatter((i) => K.flowers({ seed: i + 1, count: 12, area: [2, 2] }), w.flowers, area, { avoid: clear, seed: (w.seed || 21) + 3 });
}
function strike(me) {
  if (state.mode !== "play") return; const hp = me.node.position, range = me.c.attack.range || 2;
  let best = null, bd = range;
  live.forEach(r => { if (r.gone || r === me || !r.c.health) return; const d = Math.hypot(r.node.position.x - hp.x, r.node.position.z - hp.z); if (d <= bd) { bd = d; best = r; } });
  if (W.squash) W.squash(me.node, -.25);
  if (!best) return;
  best.hp -= me.c.attack.damage; W.shake(.15); emit(best.id + ".hit", best);
  if (best.hp <= 0) { best.gone = true; W.scene.remove(best.node); emit(best.id + ".defeated", best); emit("enemy.defeated", best); }
}
function load(id) {
  state.scene = id; state.mode = "play"; live = []; hero = null; stage.innerHTML = "";
  W = new Studio.World(stage, { look: DATA.dna.preset || "store", size: 60 });
  dress(DATA.scenes[id].world);
  DATA.scenes[id].entities.forEach(e => place(e));
  const hasShop = !!(window.SailorShop && SailorShop.items && SailorShop.items.length);
  W.hud({ coins: state.vars.coins || 0, shop: hasShop ? { label: "Shop", onClick: openShop } : false, onCoinsPlus: hasShop ? openShop : false });
  watchShop();
  const me = live.find(r => r.c.player && r.c.attack);
  if (me) W.action({ label: me.c.attack.label || "Attack", icon: "⚔️", onPress: () => strike(me) });
  emit("start");
}
load(DATA.start);
let loopW = null;
function tick() {
  if (!W || loopW === W) return; loopW = W;
  W.loop(() => {
    if (!hero || state.mode !== "play") return;
    const hp = (hero.node || hero).position;
    live.forEach(r => {
      if (r.gone || r.obj === hero) return;
      const d = Math.hypot(r.node.position.x - hp.x, r.node.position.z - hp.z);
      if (r.c.pickup && d < 1.2) { r.gone = true; W.scene.remove(r.node); W.coinsFly && W.coinsFly(r.node.position, r.c.pickup.amount || 1); emit(r.id + ".collect", r); if (r.c.pickup.item !== r.id) emit(r.c.pickup.item + ".collect", r); }
      if (r.c.trigger && r.c.trigger.by !== "ball" && d < 1.5 && !r.hit) { r.hit = true; emit(r.c.trigger.event, r); }
      if (r.c.ball) {
        if (d < 1.1) { const k = r.c.ball.kick || 9, nx = (r.node.position.x - hp.x) / (d || 1), nz = (r.node.position.z - hp.z) / (d || 1); r.vx = nx * k; r.vz = nz * k; emit(r.id + ".kick", r); }
        const f = Math.pow(r.c.ball.friction == null ? .35 : r.c.ball.friction, 1 / 60); r.vx *= f; r.vz *= f;
        r.node.position.x += r.vx / 60; r.node.position.z += r.vz / 60; W.collide && W.collide(r.node.position, .4);
        live.forEach(t => { if (!t.gone && t.c.trigger && t.c.trigger.by === "ball" && Math.hypot(t.node.position.x - r.node.position.x, t.node.position.z - r.node.position.z) < 1.5) { emit(t.c.trigger.event, r); r.vx = r.vz = 0; r.node.position.set(0, r.node.position.y, 0); } });
        return;
      }
      if (r.c.npc && r.c.npc.behaviour === "chase") { r.node.position.x += Math.sign(hp.x - r.node.position.x) * .03; r.node.position.z += Math.sign(hp.z - r.node.position.z) * .03; if (d < 1) emit("hero.hit." + r.id, r); }
    });
  });
}
tick(); const _load = load; load = (id) => { _load(id); tick(); };
if (window.Kit && Kit.hooks) Kit.hooks({ state: () => ({ mode: state.mode, scene: state.scene, vars: state.vars, entities: live.filter(r => !r.gone).length }) });
`;
}

module.exports = { compileStudio };
