//! Picture press: takes one decoded picture at a time, makes its smaller copies and packs them on the GPU itself (BC7 where supported), so a world of
//! a hundred 1024² materials costs a quarter of the graphics memory and never more than one unpacked picture of ordinary memory.
use wgpu::util::DeviceExt;
/// What to ask a device for so pictures can be stored packed. Nothing where the GPU can't (most phones): they are then stored plain.
pub fn features(a: &wgpu::Adapter) -> wgpu::Features { if crate::envx::var("SAILOR_PACK").as_deref() == Ok("0") { return wgpu::Features::empty(); } a.features() & wgpu::Features::TEXTURE_COMPRESSION_BC }
/// True where pictures have to be stored unpacked.
pub fn plain(d: &wgpu::Device) -> bool { !d.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) }
#[repr(C)] #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Job { src: u32, dst: u32, size: u32, colour: u32, out: u32, row: u32, pad: [u32; 2] }
struct Mip { size: u32, out: u32, row: u32 }
/// What a picture holds: plain numbers (normals, roughness), colour, or colour whose alpha is a cut-out mask.
#[derive(Clone, Copy, PartialEq)] pub enum Kind { Data, Colour, CutOut }
pub struct Press { src: wgpu::Buffer, out: wgpu::Buffer, mips: Vec<Mip>, halve: wgpu::ComputePipeline, pack: wgpu::ComputePipeline, binds: [Vec<wgpu::BindGroup>; 3], pub packed: bool, size: u32 }
impl Press {
    pub fn new(device: &wgpu::Device, size: u32) -> Self {
        let packed = device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC); let last = if packed { 4 } else { 1 };
        let (mut mips, mut s, mut from, mut out, mut jobs) = (vec![], size, 0, 0, vec![]);
        loop { // rows are padded to 256 bytes, which buffer-to-texture copies require
            let row = if packed { (s / 4 * 4).next_multiple_of(64) } else { s.next_multiple_of(64) }; let dst = if s == size { 0 } else { from + (s * 2) * (s * 2) };
            jobs.push(Job { src: from, dst, size: s, colour: 0, out, row, pad: [0; 2] }); mips.push(Mip { size: s, out, row }); out += row * if packed { s / 4 } else { s }; from = dst; if s <= last { break; } s /= 2; }
        let bytes = (from + s * s) as u64 * 4;
        let src = device.create_buffer(&wgpu::BufferDescriptor { label: Some("picture press in"), size: bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let out = device.create_buffer(&wgpu::BufferDescriptor { label: Some("picture press out"), size: out as u64 * 4, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("picture press"), source: wgpu::ShaderSource::Wgsl(include_str!("texpress.wgsl").into()) });
        let st = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None }; let rw = wgpu::BufferBindingType::Storage { read_only: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[st(0, rw), st(1, rw), st(2, wgpu::BufferBindingType::Uniform)] });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let pipe = |entry| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry), layout: Some(&pl), module: &module, entry_point: Some(entry), compilation_options: Default::default(), cache: None });
        let binds = [0, 1, 3].map(|colour| jobs.iter().map(|j| { let u = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::bytes_of(&Job { colour, ..*j }), usage: wgpu::BufferUsages::UNIFORM });
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: src.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() }, wgpu::BindGroupEntry { binding: 2, resource: u.as_entire_binding() }] }) }).collect());
        let (halve, pack) = (pipe("halve"), pipe(if packed { "bc7" } else { "plain" }));
        Self { src, out, mips, halve, pack, binds, packed, size }
    }
    pub fn texture(&self, device: &wgpu::Device, label: &str, layers: u32, colour: bool) -> wgpu::Texture {
        use wgpu::TextureFormat::*; let format = match (self.packed, colour) { (true, true) => Bc7RgbaUnormSrgb, (true, false) => Bc7RgbaUnorm, (false, true) => Rgba8UnormSrgb, _ => Rgba8Unorm };
        device.create_texture(&wgpu::TextureDescriptor { label: Some(label), size: wgpu::Extent3d { width: self.size, height: self.size, depth_or_array_layers: layers }, mip_level_count: self.mips.len() as u32, sample_count: 1,
            dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC, view_formats: &[] })
    }
    /// Press one `size`-square RGBA picture into `layer` of a texture made by [`Press::texture`].
    pub fn put(&self, device: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture, layer: u32, rgba: &[u8], kind: Kind) {
        assert_eq!(rgba.len(), (self.size * self.size * 4) as usize, "picture size"); queue.write_buffer(&self.src, 0, rgba);
        let mut enc = device.create_command_encoder(&Default::default());
        for (i, m) in self.mips.iter().enumerate() { let bg = &self.binds[kind as usize][i];
            if i > 0 { let mut p = enc.begin_compute_pass(&Default::default()); p.set_pipeline(&self.halve); p.set_bind_group(0, bg, &[]); let n = m.size.div_ceil(8); p.dispatch_workgroups(n, n, 1); }
            { let mut p = enc.begin_compute_pass(&Default::default()); p.set_pipeline(&self.pack); p.set_bind_group(0, bg, &[]); let n = if self.packed { m.size / 4 } else { m.size }.div_ceil(8); p.dispatch_workgroups(n, n, 1); }
            enc.copy_buffer_to_texture(wgpu::TexelCopyBufferInfo { buffer: &self.out, layout: wgpu::TexelCopyBufferLayout { offset: m.out as u64 * 4, bytes_per_row: Some(m.row * 4), rows_per_image: None } },
                wgpu::TexelCopyTextureInfo { texture: tex, mip_level: i as u32, origin: wgpu::Origin3d { x: 0, y: 0, z: layer }, aspect: wgpu::TextureAspect::All }, wgpu::Extent3d { width: m.size, height: m.size, depth_or_array_layers: 1 }); }
        queue.submit([enc.finish()]);
        #[cfg(not(target_arch = "wasm32"))] device.poll(wgpu::Maintain::Wait);
    }
}
/// The two picture arrays (colour, surface) for `layers` pictures; `next(i)` decodes picture i only when its turn comes.
pub fn arrays(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, size: u32, layers: usize, mut next: impl FnMut(usize) -> crate::actor::Picture) -> [wgpu::TextureView; 2] {
    let (size, real) = if layers == 0 { (4, 0) } else { (size, layers) }; let press = Press::new(device, size); let t = [true, false].map(|c| press.texture(device, label, layers.max(1) as u32, c));
    if real == 0 { press.put(device, queue, &t[0], 0, &[255; 64], Kind::CutOut); press.put(device, queue, &t[1], 0, &[128u8, 128, 255, 255].repeat(16), Kind::Data); }
    for i in 0..real { let p = next(i); press.put(device, queue, &t[0], i as u32, &p.albedo, Kind::CutOut); press.put(device, queue, &t[1], i as u32, &p.normal, Kind::Data); }
    t.map(|t| t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() }))
}

/// Ready-made layers of `size`-square RGBA, stored at `keep` square (halved as often as needed).
pub fn layers(device: &wgpu::Device, queue: &wgpu::Queue, press: &Press, label: &str, size: u32, data: &[u8], kind: Kind) -> wgpu::TextureView {
    let bytes = (size * size * 4) as usize; let t = press.texture(device, label, (data.len() / bytes) as u32, kind != Kind::Data);
    for (i, px) in data.chunks_exact(bytes).enumerate() { let (mut s, mut px) = (size as usize, std::borrow::Cow::Borrowed(px));
        while s > press.size as usize { let n = s / 2; let at = |x: usize, y: usize, c: usize| px[(y * s + x) * 4 + c] as u32; let d = (0..n * n * 4).map(|k| { let (x, y, c) = (k / 4 % n * 2, k / 4 / n * 2, k % 4); ((at(x, y, c) + at(x + 1, y, c) + at(x, y + 1, c) + at(x + 1, y + 1, c) + 2) / 4) as u8 }).collect::<Vec<u8>>(); px = d.into(); s = n; }
        press.put(device, queue, &t, i as u32, &px, kind); }
    t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Draws the packed texture back through the GPU's own decoder and measures how far it is from the original.
    fn psnr(rgba: &[u8], size: u32, mip: u32) -> Option<[f64; 4]> {
        let adapter = pollster::block_on(wgpu::Instance::default().request_adapter(&Default::default()))?; let f = features(&adapter); if f.is_empty() { return None; }
        let (d, q) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features: f, ..Default::default() }, None)).unwrap();
        let p = Press::new(&d, size); assert!(p.packed); let t = p.texture(&d, "t", 1, false); p.put(&d, &q, &t, 0, rgba, Kind::Data);
        let m = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl("@group(0) @binding(0) var t: texture_2d<f32>; @group(0) @binding(1) var<storage, read_write> o: array<u32>; @compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) { let n = textureDimensions(t, 0).x; if (g.x < n && g.y < n) { o[g.y * n + g.x] = pack4x8unorm(textureLoad(t, g.xy, 0)); } }".into()) });
        let pipe = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &m, entry_point: None, compilation_options: Default::default(), cache: None });
        let (rgba, size) = (&rgba[..(size >> mip).pow(2) as usize * 4], size >> mip); let n = (size * size * 4) as u64; let o = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: n, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false }); let r = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: n, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let bg = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_mip_level: mip, mip_level_count: Some(1), ..Default::default() })) }, wgpu::BindGroupEntry { binding: 1, resource: o.as_entire_binding() }] });
        let mut e = d.create_command_encoder(&Default::default()); { let mut c = e.begin_compute_pass(&Default::default()); c.set_pipeline(&pipe); c.set_bind_group(0, &bg, &[]); c.dispatch_workgroups(size.div_ceil(8), size.div_ceil(8), 1); } e.copy_buffer_to_buffer(&o, 0, &r, 0, n); q.submit([e.finish()]);
        r.slice(..).map_async(wgpu::MapMode::Read, |_| {}); d.poll(wgpu::Maintain::Wait); let b = r.slice(..).get_mapped_range(); let mut se = [0f64; 4]; for (a, b) in rgba.chunks(4).zip(b.chunks(4)) { for k in 0..4 { se[k] += (a[k] as f64 - b[k] as f64).powi(2); } }
        Some(se.map(|s| { let mse = s / (size * size) as f64; if mse == 0.0 { 99.0 } else { 10.0 * (255.0f64.powi(2) / mse).log10() } }))
    }
    #[test] fn a_plain_colour_survives_packing() { if let Some(p) = psnr(&[200u8, 91, 17, 255].repeat(64), 8, 0) { assert!(p.iter().all(|x| *x > 45.0), "{p:?}"); } }
    #[test] fn every_smaller_copy_is_there() { for mip in 0..7 { if let Some(p) = psnr(&[200u8, 91, 17, 255].repeat(256 * 256), 256, mip) { assert!(p.iter().all(|x| *x > 40.0), "copy {mip}: {p:?}"); } } }
    #[test] fn real_scans_survive_packing() {
        for n in ["oak", "brick_block", "barrel"] { let Ok(p) = crate::prop::load(n) else { continue }; let pic = p.picture(0, 512); let (Some(c), Some(s)) = (psnr(&pic.albedo, 512, 0), psnr(&pic.normal, 512, 0)) else { return };
            println!("{n} colour {c:.1?} surface {s:.1?}"); assert!(c[..3].iter().all(|x| *x > 32.0), "{n} colour {c:?}"); assert!(s.iter().all(|x| *x > 26.0), "{n} surface {s:?}"); }
    }
}
