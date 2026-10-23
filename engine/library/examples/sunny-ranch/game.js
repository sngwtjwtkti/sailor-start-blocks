// == Sunny Ranch: stage, world and look ==
const app = document.getElementById("app");
const stage = document.createElement("div"); stage.className = "stage"; app.appendChild(stage);
const W = new Studio.World(stage, { look: "golden", ground: "meadow", size: 60 });
const K = Studio.kit;
W.path([[0, 14], [0, 4], [-3, -2], [-8, -6]], 3.4);
W.path([[0, 4], [4, 0], [3, -1]], 3);
W.add(K.mountains({ distance: 75 }));
W.add(K.water({ w: 22, d: 9 }), { pos: [10, -26] });
W.add(K.barn({ w: 8, d: 6.5 }), { pos: [-9, -9], rot: 35, solid: true });
W.add(K.house({ color: "#f6e3c4" }), { pos: [14, -14], rot: -20, solid: true });
W.add(K.pen(10, 7, { gate: 3 }), { pos: [5, -6] });
W.solidBox(0, -9.6, 10, -9.4); W.solidBox(-.1, -9.5, .1, -2.5); W.solidBox(9.9, -9.5, 10.1, -2.5); W.solidBox(3.4, -2.6, 10, -2.4);
[[-14, 6], [-16, -2], [16, 8], [18, -2], [-6, 16], [12, 16]].forEach(([x, z], i) => W.add(K.tree({ seed: i + 1, kind: i % 3 ? "round" : "pine", size: 1 + (i % 2) * .3 }), { pos: [x, z], solid: .7 }));
[[-4, 3], [-5, -1], [4, 8]].forEach(([x, z], i) => W.add(K.hay(), { pos: [x, z], rot: i * 40, solid: true }));
W.add(K.cart(), { pos: [-6, 7], rot: 70, solid: true });
W.add(K.crate(), { pos: [-3.5, 6.5], rot: 15, solid: true });
W.add(K.barrel({ water: true }), { pos: [-4.5, -4], solid: .45 });
[[-2.2, 1.5], [2.2, 1.5], [2.4, 9]].forEach(([x, z]) => W.add(K.lantern(), { pos: [x, z], solid: .2 }));
W.add(K.sign({ icon: "🐴" }), { pos: [3.4, 11.5], rot: -20, solid: .3 });
W.add(K.flowers({ count: 90, area: [6, 4], seed: 2 }), { pos: [-7, 11] });
W.add(K.flowers({ count: 70, area: [5, 3], seed: 7 }), { pos: [6, 12] });
W.scatter(i => K.bush({ seed: i + 3, flowerColor: ["#ff8fb1", "#ffffff", "#ffd84d"][i % 3] }), 10, [-20, -20, 20, 20], { avoid: (x, z) => Math.abs(x) < 7 && Math.abs(z) < 14 });

// == Riders, horses and the hero ==
const hero = W.character({ hat: "cowboy", shirt: "#d8352f", pants: "#3a5a9a" });
W.add(hero.node, { pos: [0, 5] });
W.player(hero, { speed: 5.4 });
const horses = [
  { horse: W.horse({ coat: "#9a5328", mane: "#2a170c" }), at: [4, -6.5], need: 1 },
  { horse: W.horse({ coat: "#e7c08a", mane: "#fff4dc", muzzle: "#c79a6a", kind: "horse" }), at: [7.6, -6.5], need: 1 }
];
horses.forEach((h, i) => { W.add(h.horse.node, { pos: h.at, rot: 180 }); h.rider = W.character({ hat: "helmet", shirt: "#f2f2f2", vest: "#2a2a30", pants: "#f2efe6", shoes: "#1d1d22" }); W.add(h.rider.node, { pos: [h.at[0] - 1, h.at[1] + 2] }); h.bubble = W.bubble(h.rider, { icon: i ? "😊" : "🧲", bar: .2, offset: 2.4 }); });

// == Ranch rules: pads, quests and coins ==
const store = (window.Kit && Kit.store) ? Kit.store("sunny-ranch") : { get: () => null, set() {} };
const saved = store.get() || {};
let mounted = 0, mode = "play";
W.hud({ coins: saved.coins || 40, shop: { label: "Shop", onClick: () => W.toast("Shop opens soon!") } });
const pads = horses.map((h, i) => W.pad({ pos: [h.at[0] - 1.2, h.at[1] + 6], radius: 1.3, time: 1.4, enabled: i === 0,
  onEnter: () => W.action({ label: "Help Mount", icon: "horse" }), onExit: () => W.action(null),
  onComplete: p => { h.horse.mount(h.rider); h.bubble.bar(1).icon("😊"); W.action(null); mounted++; W.coinsFly(p.node.position, 20); W.shake(.15);
    store.set({ coins: W.coins + 20 });
    const next = pads[i + 1]; if (next) { next.enable(); W.target(next); } else { W.target(null); mode = "won"; }
    W.quest(next ? { title: "Stand on the blue pad", sub: "to help riders mount.", count: mounted + "/2", progress: mounted / 2 } : { title: "All riders mounted!", sub: "Great job, partner.", count: "2/2", progress: 1 }); } }));
W.target(pads[0]);
W.quest({ title: "Stand on the blue pad", sub: "to help riders mount.", count: "0/2", progress: 0, avatar: "👩‍🌾" });

// == Loop and test hooks ==
W.loop((dt, t) => { pads.forEach((p, i) => { if (p.on && !p.done) W.actionProgress(p.progress); horses[i].bubble.bar(p.done ? 1 : .2 + p.progress * .8); }); });
if (window.Kit && Kit.hooks) Kit.hooks({
  state: () => ({ mode, mounted, coins: Math.round(W.coins), x: +hero.position.x.toFixed(2), z: +hero.position.z.toFixed(2), draws: W.stats.draws, tris: W.stats.tris, fps: W.stats.fps }),
  act: (name) => { if (name === "toPad") { const p = pads.find(p => p.enabled && !p.done); if (p) hero.position.set(p.node.position.x, 0, p.node.position.z); } }
});
