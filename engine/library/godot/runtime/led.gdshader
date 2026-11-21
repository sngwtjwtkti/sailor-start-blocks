shader_type spatial;
// Engine-owned pitch-side LED boards: scrolling team-colour chevrons, flash on goals.
uniform vec3 col_a : source_color = vec3(1.0, 0.2, 0.2);
uniform vec3 col_b : source_color = vec3(0.1, 0.3, 1.0);
uniform vec3 col_c : source_color = vec3(1.0, 0.8, 0.2);
uniform float flash = 0.0;

void fragment() {
  float x = UV.x * 14.0 - TIME * 0.5;
  float id = mod(floor(x), 3.0);
  vec3 c = id < 1.0 ? col_a : (id < 2.0 ? col_b : col_c);
  float chev = step(0.5, fract(UV.x * 140.0 + abs(UV.y - 0.5) * 2.0 - TIME * 2.0));
  c = mix(c * 0.55, c, chev);
  c = mix(c, vec3(1.0), flash * step(0.5, fract(TIME * 6.0)));
  ALBEDO = c * 0.15;
  EMISSION = c * (1.6 + flash * 2.5);
  ROUGHNESS = 0.4;
}
