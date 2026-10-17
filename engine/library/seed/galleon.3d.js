// Pirate galleon, bow toward +x. Hull c2, sails c3, trim and flags c1, details ink.
const wood = 'c2', sail = 'c3', trim = 'c1';
const G = S.group();
// hull: side profile extruded across the beam, plus a rounded keel
G.prism([[-1.8, 0.3], [1.3, 0.3], [2.05, 1.05], [-0.5, 1.05], [-0.5, 1.5], [-1.8, 1.6]], 1.0, { color: wood });
G.capsule(0.22, 2.6, { rot: [0, 0, 90], pos: [-0.25, 0.3, 0], scale: [0.7, 1, 1.5], color: S.shade(wood, -0.18) });
[-1, 1].forEach(s => {
  G.box(3.7, 0.1, 0.06, { pos: [-0.1, 0.78, s * 0.52], rot: [0, 0, 7], color: sail });          // light wale stripe
  G.box(3.6, 0.07, 0.06, { pos: [-0.15, 0.55, s * 0.52], rot: [0, 0, 5], color: trim });
  for (let i = 0; i < 4; i++) G.cyl(0.07, 0.07, 0.14, { pos: [-0.2 + i * 0.55, 0.9, s * 0.55], rot: [90, 0, 0], color: 'ink' });  // cannons
  G.box(1.25, 0.06, 0.08, { pos: [-1.15, 1.6, s * 0.5], color: trim });                          // quarterdeck rail
  for (let i = 0; i < 3; i++) G.box(0.05, 0.28, 0.05, { pos: [-1.7 + i * 0.55, 1.78, s * 0.5], color: trim });
});
G.box(0.07, 0.5, 0.95, { pos: [-1.8, 1.4, 0], color: S.shade(wood, -0.1) });                    // stern
for (let i = 0; i < 3; i++) G.box(0.05, 0.17, 0.2, { pos: [-1.85, 1.35, -0.3 + i * 0.3], color: '#FFD76A', emissive: 0.9 });  // stern windows
// bowsprit and figurehead
G.limb([1.9, 1.0, 0], [2.85, 1.45, 0], 0.07, 0.04, { color: wood });
G.sphere(0.1, { pos: [1.95, 1.12, 0], color: trim });
// masts, yards, sails
function sailCloth(x, y, w, h) {                       // billowed cloth: strips bowed toward the front
  const n = 7, sw = w / n;
  for (let i = 0; i < n; i++) {
    const u = (i + 0.5) / n * 2 - 1, bulge = 0.16 * (1 - u * u), slope = -Math.atan(0.32 * u) * 180 / Math.PI;
    G.box(0.045, h, sw * 1.06, { pos: [x + bulge, y, u * w / 2], rot: [0, slope, 0], color: i % 2 ? sail : S.shade(sail, -0.05) });
  }
}
function mast(x, h, w) {
  G.limb([x, 1.0, 0], [x, 1.0 + h, 0], 0.09, 0.05, { color: S.shade(wood, -0.25) });
  const tiers = Math.max(2, Math.round(h / 1.0)), gap = 0.07;
  for (let i = 0; i < tiers; i++) {
    const ww = w * (1 - i * 0.2), hh = (h - 0.55) / tiers - gap, y0 = 1.3 + i * (h - 0.55) / tiers;
    G.limb([x, y0 + hh + 0.04, -ww / 2 - 0.04], [x, y0 + hh + 0.04, ww / 2 + 0.04], 0.035, 0.035, { color: wood });  // yard
    sailCloth(x + 0.03, y0 + hh / 2, ww, hh);
  }
  G.wedge(0.5, 0.24, 0.04, { pos: [x - 0.25, 1.0 + h + 0.02, 0], rot: [0, 0, 180], color: trim });
  G.sphere(0.06, { pos: [x, 1.0 + h + 0.02, 0], color: trim });
}
mast(0.9, 2.7, 1.45); mast(-0.25, 3.1, 1.6); mast(-1.25, 2.1, 1.15);
S.camera('three-quarter'); S.outline(1);
