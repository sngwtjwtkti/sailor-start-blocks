// Lighthouse on a rock. Stripes c1 and c3, roof c1, rock c2, light emissive.
const L = S.group();
// rocks: faceted blobs
[[0, 0.15, 0, 1.25, 0.5], [0.8, 0.12, 0.35, 0.65, 0.4], [-0.75, 0.1, -0.3, 0.7, 0.38], [0.2, 0.1, -0.85, 0.6, 0.34], [-0.2, 0.08, 0.9, 0.55, 0.3]].forEach(r => L.sphere(r[3], { pos: [r[0], r[1], r[2]], scale: [1, r[4] / r[3], 1], flat: true, seg: 7, color: r[3] > 1 ? 'c2' : S.shade('c2', 0.12) }));
L.cyl(0.78, 0.78, 0.12, { pos: [0, 0.5, 0], color: S.shade('c2', -0.1), flat: true, seg: 10 });
// tapered tower with bands
const bands = 6, base = 0.62, top = 0.38, hgt = 3.0;
for (let i = 0; i < bands; i++) {
  const t0 = i / bands, t1 = (i + 1) / bands, r0 = base + (top - base) * t0, r1 = base + (top - base) * t1;
  L.cyl(r1, r0, hgt / bands + 0.002, { pos: [0, 0.56 + hgt * (t0 + t1) / 2, 0], color: i % 2 ? 'c1' : 'c3', seg: 20 });
}
// door and windows
L.box(0.2, 0.36, 0.05, { pos: [0, 0.8, base - 0.02], color: S.shade('c2', -0.2) });
[1.55, 2.5].forEach(y => { L.box(0.11, 0.18, 0.05, { pos: [0, y, 0.48 - (y - 1.5) * 0.1], color: '#FFD76A', emissive: 0.85 }); });
// gallery
const gy = 0.56 + hgt;
L.cyl(0.58, 0.46, 0.14, { pos: [0, gy + 0.05, 0], color: S.shade('c3', -0.1) });
L.torus(0.56, 0.03, { pos: [0, gy + 0.34, 0], rot: [90, 0, 0], color: 'ink', seg: 20 });
for (let i = 0; i < 10; i++) { const a = i / 10 * Math.PI * 2; L.cyl(0.02, 0.02, 0.27, { pos: [Math.cos(a) * 0.56, gy + 0.2, Math.sin(a) * 0.56], color: 'ink', seg: 5 }); }
// lantern room
L.cyl(0.3, 0.3, 0.5, { pos: [0, gy + 0.4, 0], color: '#FFE08A', emissive: 0.95, seg: 16 });
for (let i = 0; i < 4; i++) { const a = i / 4 * Math.PI * 2 + 0.78; L.box(0.05, 0.54, 0.05, { pos: [Math.cos(a) * 0.3, gy + 0.4, Math.sin(a) * 0.3], color: 'ink' }); }
L.cyl(0.4, 0.4, 0.07, { pos: [0, gy + 0.69, 0], color: 'c1' });
L.cone(0.36, 0.38, { pos: [0, gy + 0.93, 0], color: 'c1' });
L.sphere(0.07, { pos: [0, gy + 1.17, 0], color: 'ink' });
S.camera('three-quarter'); S.outline(1);
