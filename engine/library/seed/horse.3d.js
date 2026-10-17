// Low-poly horse, faces +x. Coat = c1, mane/tail/hooves = c2, markings = c3.
const R = Math.PI / 180, coat = 'c1', dark = 'c2', pale = 'c3';
const H = S.group();

// barrel, chest and haunches blend into one body
H.capsule(0.47, 0.95, { rot: [0, 0, 90], pos: [0, 1.4, 0], scale: [1, 1, 0.88], color: coat });
H.sphere(0.55, { pos: [-0.6, 1.44, 0], scale: [0.95, 1.02, 0.88], color: coat });
H.sphere(0.5, { pos: [0.62, 1.5, 0], scale: [0.95, 1.05, 0.86], color: coat });
H.sphere(0.36, { pos: [0.1, 1.1, 0], scale: [1.7, 0.6, 0.95], color: S.shade(coat, -0.1) });

// neck: base at the withers, leaning forward
const nb = [0.72, 1.62, 0], na = 36, nl = 1.0, nd = [Math.sin(na * R), Math.cos(na * R)];
const nt = [nb[0] + nd[0] * nl, nb[1] + nd[1] * nl, 0];
H.limb(nb, nt, 0.3, 0.17, { color: coat });

// head hangs forward and down from the top of the neck
const hd = [Math.cos(38 * R), -Math.sin(38 * R)];              // head direction in the x/y plane
const hp = t => [nt[0] + hd[0] * t, nt[1] + hd[1] * t, 0];
H.limb(hp(-0.02), hp(0.34), 0.19, 0.15, { color: coat });       // skull to cheek
H.limb(hp(0.3), hp(0.62), 0.15, 0.115, { color: S.mix(coat, pale, 0.18) }); // muzzle
H.sphere(0.115, { pos: hp(0.66), scale: [1.1, 0.95, 0.9], color: S.mix(coat, pale, 0.45) });
[-1, 1].forEach(s => {
  H.cone(0.06, 0.26, { pos: [nt[0] - 0.03, nt[1] + 0.2, s * 0.1], rot: [s * 10, 0, 8], color: coat });         // ears
  H.sphere(0.04, { pos: [hp(0.17)[0] + 0.02, hp(0.17)[1] + 0.07, s * 0.165], color: 'ink' });                  // eye
  H.sphere(0.012, { pos: [hp(0.17)[0] + 0.04, hp(0.17)[1] + 0.09, s * 0.2], color: '#ffffff', emissive: 1 });
  H.sphere(0.02, { pos: [hp(0.66)[0] - 0.01, hp(0.66)[1] + 0.02, s * 0.075], color: 'ink' });                  // nostril
});
// mane along the back of the neck, then a forelock
for (let i = 0; i < 8; i++) {
  const t = i / 7, r = 0.15 - t * 0.035;
  H.sphere(r, { pos: [nb[0] + nd[0] * nl * t - nd[1] * 0.2, nb[1] + nd[1] * nl * t + nd[0] * 0.2, 0], scale: [0.8, 1.2, 0.5], rot: [0, 0, -na], color: dark });
}
H.sphere(0.1, { pos: [nt[0] + 0.1, nt[1] + 0.1, 0], scale: [0.9, 1.2, 0.5], color: dark });

// tail: a flowing chain from the rump
const tp = [[-1.05, 1.78, 0], [-1.3, 1.58, 0], [-1.42, 1.2, 0], [-1.4, 0.8, 0]], tr = [0.11, 0.11, 0.09, 0.05];
for (let i = 0; i < 3; i++) H.limb(tp[i], tp[i + 1], tr[i], tr[i + 1], { color: dark });

// legs: thigh, cannon, white sock, hoof (hind legs bend back)
function leg(x, z, hind) {
  const hip = [x, 1.12, z], knee = hind ? [x - 0.1, 0.62, z] : [x + 0.02, 0.6, z], fet = [knee[0] - (hind ? 0.03 : 0), 0.17, z];
  H.limb(hip, knee, hind ? 0.2 : 0.15, 0.1, { color: coat });
  H.limb(knee, fet, 0.085, 0.07, { color: coat });
  H.cyl(0.082, 0.085, 0.16, { pos: [fet[0], 0.15, z], color: pale });
  H.cyl(0.1, 0.12, 0.1, { pos: [fet[0], 0.045, z], color: dark });
}
leg(0.64, 0.2, false); leg(0.58, -0.2, false); leg(-0.66, 0.22, true); leg(-0.62, -0.22, true);

S.camera('three-quarter'); S.outline(1);
