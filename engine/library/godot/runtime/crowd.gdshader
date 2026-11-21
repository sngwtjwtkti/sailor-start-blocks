shader_type spatial;
// Engine-owned crowd: per-fan colour, idle sway, the bounce rises with stadium excitement.
uniform float excite = 0.0;
varying vec3 tint;

void vertex() {
  vec3 o = MODEL_MATRIX[3].xyz;
  float h = fract(sin(dot(o.xz, vec2(12.9898, 78.233))) * 43758.5453);
  float wave = sin(TIME * (2.5 + h * 3.5) + h * 6.2831) * 0.5 + 0.5;
  VERTEX.y += (0.03 + excite * (0.25 + h * 0.3)) * wave;
  VERTEX.x += sin(TIME * 1.3 + h * 20.0) * 0.03;
  tint = COLOR.rgb;
}

void fragment() {
  ALBEDO = tint;
  ROUGHNESS = 0.95;
}
