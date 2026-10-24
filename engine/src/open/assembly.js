"use strict";
// Assembly guard: Sailor's engine already owns rendering, cameras, lighting, input, particles, audio, saving and HUD.
// Claude assembles games from those parts; any NEW line that rebuilds one of them is rejected with the part to use instead.
// Only lines that were not already in the game before this build are checked, so older games are never trapped.
const RULES = [
  [/new\s+THREE\.WebGLRenderer\b|\.getContext\(\s*["'`](webgl2?|experimental-webgl)["'`]/, "do not create your own 3D renderer: use new Studio.World(stage, { mood, style }) which already renders, lights and shadows the scene"],
  [/new\s+THREE\.(Scene|PerspectiveCamera|OrthographicCamera)\b/, "do not build your own scene or camera: Studio.World has them; follow the hero with W.player(...) and tune camDist/camPitch/camLead"],
  [/new\s+THREE\.(DirectionalLight|AmbientLight|HemisphereLight|PointLight|SpotLight)\b/, "do not add your own lights: pick a mood (W.setMood) or Visual DNA lighting (W.setStyle)"],
  [/\bEffectComposer\b|new\s+THREE\.(ShaderMaterial|RawShaderMaterial)\b|gl_FragColor|onBeforeCompile/, "do not write shaders or post-processing: Visual DNA (W.setStyle) restyles everything"],
  [/new\s+THREE\.Points\b|new\s+THREE\.PointsMaterial\b/, "do not write particle systems: use W.vfx(pos, preset) or Feel.fx.burst"],
  [/new\s+THREE\.(GLTFLoader|OBJLoader|FBXLoader|TextureLoader)\b/, "do not load files yourself: use Studio.model(id), Studio.texture(id) and Studio.sound(id) from the asset library"],
  [/new\s+(window\.)?(AudioContext|webkitAudioContext)\b|new\s+Audio\s*\(/, "do not build your own audio: use Feel.sfx(name), Feel.music.play(mood) or Kit.sound"],
  [/\brequestAnimationFrame\s*\(/, "do not write your own frame loop: use W.loop(dt => ...) for 3D or Kit.loop(dt => ...) for 2D"],
  [/\b(function|const|let|var)\s+(createJoystick|makeJoystick|joystick|virtualJoystick|buildJoystick)\b/i, "do not build a joystick: Studio's W.player(...) already includes the touch joystick and action button"],
  [/\b(function|const|let|var)\s+(applyGravity|integrate|resolveCollision|physicsStep|stepPhysics)\b/i, "do not write your own physics: use const P = await Studio.physics(W) and P.body(mesh, {...})"],
];
const added = (js, base) => {
  const seen = new Set(String(base || "").split("\n").map(l => l.trim()));
  return String(js || "").split("\n").map((l, i) => [l, i]).filter(([l]) => l.trim() && !seen.has(l.trim()));
};

// Duplicate top-level functions across files means the same system was written twice.
function duplicates(js) {
  const seen = new Map(), out = [];
  let file = "main.js";
  String(js || "").split("\n").forEach((l, i) => {
    const m = l.match(/^\/\/ @file (\S+)/); if (m) { file = m[1]; return; }
    const d = l.match(/^(?:function\s+([A-Za-z_$][\w$]*)\s*\(|(?:const|let|var|class)\s+([A-Za-z_$][\w$]*)\s*=?\s*(?:\(|function|class|\{|$))/);
    const name = d && (d[1] || d[2]); if (!name) return;
    if (seen.has(name) && seen.get(name) !== file) out.push("game.js line " + (i + 1) + ": " + name + " is already defined in " + seen.get(name) + ". Reuse it instead of writing it again");
    else if (!seen.has(name)) seen.set(name, file);
  });
  return out;
}

function assemblyLint(js, baseline) {
  const errors = [];
  const fresh = added(js, baseline);
  fresh.forEach(([line, i]) => {
    const code = line.replace(/(^|[^:"'`\\])\/\/.*$/, "$1");
    RULES.forEach(([re, msg]) => { if (re.test(code) && errors.length < 10) errors.push("game.js line " + (i + 1) + ": " + msg); });
  });
  const freshText = fresh.map(([l]) => l).join("\n");
  if (/\bTHREE\./.test(freshText) && !/\bStudio\b/.test(js) && !/\bSailor3D\b/.test(js))
    errors.push("3D games are assembled on Sailor Studio: start with new Studio.World(stage, { mood, style }) and use Studio.model, W.player, W.vfx instead of raw three.js");
  const dup = duplicates(js), base = new Set(duplicates(baseline).map(e => e.replace(/^game\.js line \d+: /, "")));
  dup.filter(e => !base.has(e.replace(/^game\.js line \d+: /, ""))).slice(0, 4).forEach(e => errors.push(e));
  return errors;
}
module.exports = { assemblyLint, RULES };
