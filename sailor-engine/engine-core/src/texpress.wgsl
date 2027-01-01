// Turns one picture into a full chain of smaller copies and packs each one for the GPU: BC7 (mode 6, a quarter of the memory) where the GPU can read it, plain bytes where it can't.
struct Job { src: u32, dst: u32, size: u32, colour: u32, out: u32, row: u32, pad0: u32, pad1: u32 };
@group(0) @binding(0) var<storage, read_write> px: array<u32>;
@group(0) @binding(1) var<storage, read_write> packed: array<u32>;
@group(0) @binding(2) var<uniform> job: Job;

fn linear(c: vec4<f32>) -> vec4<f32> { if ((job.colour & 1u) == 0u) { return c; } return vec4(pow(c.rgb, vec3(2.2)), c.a); }
/// Next smaller copy: averaged in linear light; for cut-outs alpha is kept strong so distant hair and leaves do not thin out.
@compute @workgroup_size(8, 8) fn halve(@builtin(global_invocation_id) g: vec3<u32>) {
    let n = job.size; if (g.x >= n || g.y >= n) { return; } let w = n * 2u; let o = job.src + g.y * 2u * w + g.x * 2u;
    var s = (linear(unpack4x8unorm(px[o])) + linear(unpack4x8unorm(px[o + 1u])) + linear(unpack4x8unorm(px[o + w])) + linear(unpack4x8unorm(px[o + w + 1u]))) * 0.25;
    if ((job.colour & 1u) != 0u) { s = vec4(pow(s.rgb, vec3(1.0 / 2.2)), s.a); } if ((job.colour & 2u) != 0u) { s.a = min(s.a * 1.08, 1.0); }
    px[job.dst + g.y * n + g.x] = pack4x8unorm(s);
}
@compute @workgroup_size(8, 8) fn plain(@builtin(global_invocation_id) g: vec3<u32>) {
    if (g.x >= job.size || g.y >= job.size) { return; } packed[job.out + g.y * job.row + g.x] = px[job.dst + g.y * job.size + g.x];
}

var<private> bits: array<u32, 4>; var<private> at: u32;
fn put(v: u32, n: u32) { let w = at >> 5u; let s = at & 31u; bits[w] |= v << s; if (s + n > 32u) { bits[w + 1u] |= v >> (32u - s); } at += n; }
struct End { q: vec4<u32>, p: u32, v: vec4<f32> };
/// Nearest 7-bit-plus-shared-bit endpoint.
fn quant(e: vec4<f32>) -> End {
    var best: End; var err = 1e9;
    for (var p = 0u; p < 2u; p++) { let q = clamp(round((e - f32(p)) * 0.5), vec4(0.0), vec4(127.0)); let v = q * 2.0 + f32(p); let d = v - e; let r = dot(d, d); if (r < err) { err = r; best = End(vec4<u32>(q), p, v); } }
    return best;
}
fn weight(i: u32) -> f32 { return floor(f32(i) * 64.0 / 15.0 + 0.5); }
var<private> c: array<vec4<f32>, 16>; var<private> idx: array<u32, 16>;
fn fit(a: vec4<f32>, b: vec4<f32>) -> f32 {
    let d = b - a; let l = max(dot(d, d), 1e-4); var e = 0.0;
    for (var i = 0u; i < 16u; i++) { let k = u32(round(clamp(dot(c[i] - a, d) / l, 0.0, 1.0) * 15.0)); idx[i] = k; let r = floor(a + d * weight(k) / 64.0 + 0.5) - c[i]; e += dot(r, r); }
    return e;
}
@compute @workgroup_size(8, 8) fn bc7(@builtin(global_invocation_id) g: vec3<u32>) {
    let n = job.size / 4u; if (g.x >= n || g.y >= n) { return; }
    var mean = vec4(0.0); var lo = vec4(255.0); var hi = vec4(0.0);
    for (var i = 0u; i < 16u; i++) { let v = round(unpack4x8unorm(px[job.dst + (g.y * 4u + i / 4u) * job.size + g.x * 4u + i % 4u]) * 255.0); c[i] = v; mean += v / 16.0; lo = min(lo, v); hi = max(hi, v); }
    // The line through the block's colours that they spread along most.
    var m = mat4x4<f32>(); for (var i = 0u; i < 16u; i++) { let d = c[i] - mean; m[0] += d * d.x; m[1] += d * d.y; m[2] += d * d.z; m[3] += d * d.w; }
    var ax = hi - lo; for (var i = 0u; i < 4u; i++) { if (abs(m[i][i]) > 1.0 && ax[i] > 0.0) { let t = m * ax; let l = max(max(abs(t.x), abs(t.y)), max(abs(t.z), abs(t.w))); if (l > 1e-3) { ax = t / l; } } }
    for (var k = 0u; k < 6u; k++) { let t = m * ax; let l = max(max(abs(t.x), abs(t.y)), max(abs(t.z), abs(t.w))); if (l > 1e-3) { ax = t / l; } }
    let len = length(ax); var a = quant(mean); var b = a;
    if (len > 1e-4) { ax /= len; var t0 = 1e9; var t1 = -1e9; for (var i = 0u; i < 16u; i++) { let t = dot(c[i] - mean, ax); t0 = min(t0, t); t1 = max(t1, t); }
        a = quant(clamp(mean + ax * t0, vec4(0.0), vec4(255.0))); b = quant(clamp(mean + ax * t1, vec4(0.0), vec4(255.0))); }
    var err = fit(a.v, b.v); var keep = idx;
    // Twice: given who landed where, solve for the two ends that fit best.
    for (var pass_ = 0u; pass_ < 2u; pass_++) {
        var aa = 0.0; var ab = 0.0; var bb = 0.0; var xa = vec4(0.0); var xb = vec4(0.0);
        for (var i = 0u; i < 16u; i++) { let w = weight(idx[i]) / 64.0; let u = 1.0 - w; aa += u * u; ab += u * w; bb += w * w; xa += c[i] * u; xb += c[i] * w; }
        let det = aa * bb - ab * ab; if (abs(det) < 1e-3) { break; }
        let na = quant(clamp((xa * bb - xb * ab) / det, vec4(0.0), vec4(255.0))); let nb = quant(clamp((xb * aa - xa * ab) / det, vec4(0.0), vec4(255.0)));
        let e = fit(na.v, nb.v); if (e < err) { err = e; a = na; b = nb; keep = idx; } else { break; }
    }
    // The format drops the first index's top bit, so the ends are swapped when that bit would be set.
    if (keep[0] > 7u) { let t = a; a = b; b = t; for (var i = 0u; i < 16u; i++) { keep[i] = 15u - keep[i]; } }
    bits = array<u32, 4>(0u, 0u, 0u, 0u); at = 0u; put(64u, 7u);
    for (var k = 0u; k < 4u; k++) { put(a.q[k], 7u); put(b.q[k], 7u); } put(a.p, 1u); put(b.p, 1u); put(keep[0], 3u); for (var i = 1u; i < 16u; i++) { put(keep[i], 4u); }
    let o = job.out + g.y * job.row + g.x * 4u; packed[o] = bits[0]; packed[o + 1u] = bits[1]; packed[o + 2u] = bits[2]; packed[o + 3u] = bits[3];
}
