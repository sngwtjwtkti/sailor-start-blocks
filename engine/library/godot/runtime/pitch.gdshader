shader_type spatial;
// Engine-owned broadcast pitch: mower stripes, FIFA markings scaled to the pitch, goal-mouth wear, grain.
uniform vec2 size = vec2(121.0, 84.0);
uniform vec2 pitch = vec2(105.0, 68.0);
uniform int stripes = 12;
uniform int pattern = 0; // 0 straight, 1 checker, 2 radial
uniform vec3 grass_a : source_color = vec3(0.17, 0.4, 0.15);
uniform vec3 grass_b : source_color = vec3(0.13, 0.32, 0.12);
uniform vec3 runoff : source_color = vec3(0.11, 0.27, 0.1);
uniform vec3 line_col : source_color = vec3(0.95, 0.96, 0.93);

float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float noise(vec2 p) { vec2 i = floor(p); vec2 f = fract(p); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y); }
float ln(float d, float w) { float a = fwidth(d) + 0.0001; return 1.0 - smoothstep(w * 0.5, w * 0.5 + a, d); }
float seg(vec2 p, vec2 a, vec2 b) { vec2 pa = p - a, ba = b - a; float h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0); return length(pa - ba * h); }

void fragment() {
  vec2 p = (UV - 0.5) * size;
  float hl = pitch.x * 0.5, hw = pitch.y * 0.5, k = pitch.x / 105.0, lw = 0.12;
  bool inside = abs(p.x) <= hl + 0.06 && abs(p.y) <= hw + 0.06;
  float band = pitch.x / float(stripes);
  float s = mod(floor((p.x + hl) / band), 2.0);
  if (pattern == 1) s = mod(s + floor((p.y + hw) / band), 2.0);
  if (pattern == 2) s = mod(floor(length(p) / band), 2.0);
  vec3 g = inside ? mix(grass_a, grass_b, s) : runoff;
  float n = noise(p * 1.7) * 0.6 + noise(p * 9.0) * 0.4;
  g *= 0.9 + n * 0.18;
  // wear in the goal mouths and penalty spots
  vec2 q = vec2(hl - abs(p.x), p.y);
  float wear = exp(-dot(q - vec2(5.0 * k, 0.0), q - vec2(5.0 * k, 0.0)) / (18.0 * k)) * 0.5 + exp(-length(q - vec2(11.0 * k, 0.0)) * 1.4) * 0.6;
  g = mix(g, vec3(0.42, 0.36, 0.22), clamp(wear * (0.5 + n * 0.5), 0.0, 0.55));
  float L = 0.0;
  vec2 a = abs(p);
  if (a.y <= hw + lw) L = max(L, ln(abs(a.x - hl), lw));
  if (a.x <= hl + lw) L = max(L, ln(abs(a.y - hw), lw));
  if (a.y <= hw) L = max(L, ln(a.x, lw));
  L = max(L, ln(abs(length(p) - 9.15 * k), lw));
  L = max(L, 1.0 - smoothstep(0.18, 0.22, length(p)));
  float pa = 16.5 * k, pw = 20.16 * k, ga = 5.5 * k, gw = 9.16 * k;
  L = max(L, ln(seg(vec2(q.x, a.y), vec2(pa, 0.0), vec2(pa, pw)), lw));
  L = max(L, ln(seg(vec2(q.x, a.y), vec2(0.0, pw), vec2(pa, pw)), lw));
  L = max(L, ln(seg(vec2(q.x, a.y), vec2(ga, 0.0), vec2(ga, gw)), lw));
  L = max(L, ln(seg(vec2(q.x, a.y), vec2(0.0, gw), vec2(ga, gw)), lw));
  L = max(L, 1.0 - smoothstep(0.15, 0.19, length(q - vec2(11.0 * k, 0.0))));
  if (q.x > pa) L = max(L, ln(abs(length(q - vec2(11.0 * k, 0.0)) - 9.15 * k), lw));
  L = max(L, ln(abs(length(vec2(q.x, hw - a.y)) - 1.0), lw) * step(q.x, 1.0) * step(hw - a.y, 1.0));
  ALBEDO = mix(g, line_col, L * 0.92);
  ROUGHNESS = mix(0.92, 0.75, s);
  SPECULAR = 0.25;
}
