struct VOut { @builtin(position) pos: vec4<f32>, @location(0) color: vec4<f32> };
@vertex fn vs(@location(0) pos: vec2<f32>, @location(1) color: vec4<f32>) -> VOut {
    var o: VOut; o.pos = vec4<f32>(pos, 0.0, 1.0); o.color = color; return o;
}
// Colours are authored in sRGB; the sRGB target re-encodes, so linearise first.
@fragment fn fs(i: VOut) -> @location(0) vec4<f32> { return vec4<f32>(pow(i.color.rgb, vec3<f32>(2.2)), i.color.a); }
