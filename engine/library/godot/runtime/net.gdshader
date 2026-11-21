shader_type spatial;
render_mode cull_disabled;
// Engine-owned goal net: diamond mesh cut with alpha scissor, idle wind and a damped billow on impact.
uniform vec3 impact = vec3(0.0, -50.0, 0.0);
uniform vec3 push_dir = vec3(1.0, 0.0, 0.0);
uniform float age = 99.0;
uniform float strength = 1.0;
varying vec3 wp;

void vertex() {
  vec3 w = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
  float edge = sin(clamp(UV.x, 0.0, 1.0) * PI) * sin(clamp(UV.y, 0.0, 1.0) * PI);
  float fall = max(0.0, 1.0 - distance(w, impact) / 2.4);
  float amp = 0.55 * strength * exp(-age * 3.2) * cos(age * 11.0) * fall * edge;
  float wind = sin(TIME * 1.4 + w.y * 3.0 + w.z * 2.0) * 0.012 * edge;
  vec3 off = push_dir * (amp + wind);
  VERTEX += (inverse(MODEL_MATRIX) * vec4(off, 0.0)).xyz;
  wp = w;
}

void fragment() {
  float a = dot(wp, vec3(1.0, 1.0, 0.6)) / 0.13;
  float b = dot(wp, vec3(0.6, -1.0, 1.0)) / 0.13;
  vec2 f = abs(fract(vec2(a, b)) - 0.5);
  ALPHA = step(0.42, max(f.x, f.y));
  ALPHA_SCISSOR_THRESHOLD = 0.5;
  ALBEDO = vec3(0.96);
  ROUGHNESS = 0.8;
}
