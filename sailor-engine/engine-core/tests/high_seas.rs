//! The sea is a world-wide switch, so this game is tested in a process of its own.
use engine_core::{game::Project, gamerules::playtest, terrain};
#[test]
fn a_captain_can_win_the_sea_battle() {
    let (p, _) = Project::from_json(include_str!("../games/high_seas.json")).unwrap(); let r = playtest(&p, 400.0);
    println!("{} in {:.0} s with {:.0}% hull", r.outcome, r.seconds, r.health);
    assert!(terrain::is_sea()); assert_eq!(r.outcome, "won"); assert!(r.seconds > 30.0, "three raiders in {} s is no battle", r.seconds); assert!(r.health < 99.0, "the raiders never hit back");
    the_gpu_draws_the_islands_the_physics_knows();
}
/// Runs the shader's own height function on a compute adapter and compares it with the one ships run aground on.
fn the_gpu_draws_the_islands_the_physics_knows() {
    use wgpu::util::DeviceExt; terrain::set_sea(Some(0.5)); assert!(terrain::height(0.0, 0.0) < terrain::WATER_LEVEL - 4.0, "the journey starts in deep water");
    let Some(a) = pollster::block_on(wgpu::Instance::default().request_adapter(&Default::default())) else { return }; let (d, q) = pollster::block_on(a.request_device(&Default::default(), None)).unwrap();
    let text = terrain::shader_text(); let (i, j) = (text.find("// --- Mirrors of terrain.rs").unwrap(), text.find("fn wave_grad").unwrap());
    let src = format!("{}\n@group(0) @binding(0) var<storage, read> p: array<vec2<f32>>; @group(0) @binding(1) var<storage, read_write> h: array<f32>; @compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {{ if (g.x < arrayLength(&p)) {{ h[g.x] = t_height(p[g.x].x, p[g.x].y); }} }}", &text[i..j]);
    let m = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(src.into()) }); let pipe = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &m, entry_point: None, compilation_options: Default::default(), cache: None });
    let pts: Vec<[f32; 2]> = (0..4096).map(|k| [(k % 64) as f32 * 21.3 - 670.0, (k / 64) as f32 * 21.7 - 690.0]).collect(); let n = pts.len() as u64 * 4; use wgpu::BufferUsages as U;
    let i = d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&pts), usage: U::STORAGE }); let o = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: n, usage: U::STORAGE | U::COPY_SRC, mapped_at_creation: false }); let r = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: n, usage: U::MAP_READ | U::COPY_DST, mapped_at_creation: false });
    let bg = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: i.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: o.as_entire_binding() }] });
    let mut e = d.create_command_encoder(&Default::default()); { let mut c = e.begin_compute_pass(&Default::default()); c.set_pipeline(&pipe); c.set_bind_group(0, &bg, &[]); c.dispatch_workgroups(64, 1, 1); } e.copy_buffer_to_buffer(&o, 0, &r, 0, n); q.submit([e.finish()]);
    r.slice(..).map_async(wgpu::MapMode::Read, |_| {}); d.poll(wgpu::Maintain::Wait); let v = r.slice(..).get_mapped_range(); let h: &[f32] = bytemuck::cast_slice(&v); let worst = pts.iter().zip(h).map(|(p, h)| (terrain::height(p[0], p[1]) - h).abs()).fold(0.0, f32::max);
    println!("worst difference {worst} m; land {:.0}%", h.iter().filter(|h| **h > terrain::WATER_LEVEL).count() as f32 / 40.96); assert!(worst < 0.05, "{worst} m apart");
}
