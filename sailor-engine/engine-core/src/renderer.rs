//! wgpu renderer: instanced meshes, directional sun + ambient lighting, depth buffer.
//! `Scene` draws into any texture view; `Renderer` wraps it with a window surface,
//! and `screenshot` renders offscreen to a PNG (no window or physical GPU needed).
use crate::{camera::Camera, sim::DrawItem};
use glam::{Mat4, Vec3};
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SKY: [f32; 4] = [0.55, 0.75, 0.95, 1.0];

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex { pos: [f32; 3], normal: [f32; 3] }

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct InstanceRaw { model: [[f32; 4]; 4], normal: [[f32; 4]; 3], color: [f32; 4] }

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals { view_proj: [[f32; 4]; 4], sun_dir: [f32; 4], sun_color: [f32; 4], ambient: [f32; 4], sky: [f32; 4], eye: [f32; 4] }

fn cube() -> (Vec<Vertex>, Vec<u16>) {
    let (mut v, mut i) = (vec![], vec![]);
    for n in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z] {
        let u = if n.y.abs() > 0.5 { Vec3::X } else { Vec3::Y };
        let w = n.cross(u);
        let b = v.len() as u16;
        for (a, c) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            v.push(Vertex { pos: ((n + u * a + w * c) * 0.5).into(), normal: n.into() });
        }
        i.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    (v, i)
}
fn crossing_quads() -> (Vec<Vertex>, Vec<u16>) {
    let mut v = vec![];
    for (p, n) in [([[-0.5, -0.5, 0.0], [0.5, -0.5, 0.0], [0.5, 0.5, 0.0], [-0.5, 0.5, 0.0]], [0.0, 0.0, 1.0]),
                   ([[0.0, -0.5, -0.5], [0.0, -0.5, 0.5], [0.0, 0.5, 0.5], [0.0, 0.5, -0.5]], [1.0, 0.0, 0.0])] {
        for q in p { v.push(Vertex { pos: q, normal: n }); }
    }
    (v, vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7])
}
fn sphere(seg: u16, rings: u16) -> (Vec<Vertex>, Vec<u16>) {
    let (mut v, mut i) = (vec![], vec![]);
    for r in 0..=rings {
        let th = r as f32 / rings as f32 * std::f32::consts::PI;
        for s in 0..=seg {
            let ph = s as f32 / seg as f32 * std::f32::consts::TAU;
            let n = Vec3::new(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
            v.push(Vertex { pos: (n * 0.5).into(), normal: n.into() });
        }
    }
    for r in 0..rings { for s in 0..seg {
        let a = r * (seg + 1) + s; let b = a + seg + 1;
        i.extend([a, b, a + 1, a + 1, b, b + 1]);
    } }
    (v, i)
}

struct Mesh { vbuf: wgpu::Buffer, ibuf: wgpu::Buffer, count: u32 }

pub struct Scene {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    meshes: Vec<Mesh>,
    globals: wgpu::Buffer,
    bg: wgpu::BindGroup,
    inst: wgpu::Buffer,
    inst_cap: usize,
    depth: wgpu::TextureView,
}

fn depth_view(device: &wgpu::Device, w: u32, h: u32) -> wgpu::TextureView {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"), size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: DEPTH, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
    }).create_view(&Default::default())
}
fn inst_buffer(device: &wgpu::Device, cap: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instances"), size: (cap * std::mem::size_of::<InstanceRaw>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    })
}

impl Scene {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat, w: u32, h: u32) -> Self {
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"), size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"), layout: &bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shader"), source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&bgl], push_constant_ranges: &[] });
        let vattrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        let iattrs = wgpu::vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lit-instanced"), layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader, entry_point: Some("vs"), compilation_options: Default::default(),
                buffers: &[
                    wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &vattrs },
                    wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<InstanceRaw>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &iattrs },
                ],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader, entry_point: Some("fs"), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: true, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(), multiview: None, cache: None,
        });
        let meshes = [cube(), crossing_quads(), sphere(24, 16)].into_iter().map(|(v, i)| Mesh {
            vbuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("verts"), contents: bytemuck::cast_slice(&v), usage: wgpu::BufferUsages::VERTEX }),
            ibuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("indices"), contents: bytemuck::cast_slice(&i), usage: wgpu::BufferUsages::INDEX }),
            count: i.len() as u32,
        }).collect();
        let inst = inst_buffer(&device, 256);
        let depth = depth_view(&device, w.max(1), h.max(1));
        Self { device, queue, pipeline, meshes, globals, bg, inst, inst_cap: 256, depth }
    }

    pub fn resize(&mut self, w: u32, h: u32) { self.depth = depth_view(&self.device, w.max(1), h.max(1)); }

    pub fn draw(&mut self, target: &wgpu::TextureView, cam: &Camera, items: &[DrawItem]) {
        let sun = Vec3::new(-0.4, -1.0, -0.3).normalize();
        let g = Globals {
            view_proj: cam.view_proj().to_cols_array_2d(), sun_dir: sun.extend(0.0).into(),
            sun_color: [1.0, 0.93, 0.8, 1.0], ambient: [0.42, 0.48, 0.58, 1.0], sky: SKY, eye: cam.eye.extend(1.0).into(),
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));
        // Group instances by mesh so each mesh is one instanced draw call.
        let mut raws: Vec<InstanceRaw> = Vec::with_capacity(items.len());
        let mut ranges = vec![];
        for m in 0..self.meshes.len() as u32 {
            let start = raws.len() as u32;
            for d in items.iter().filter(|d| d.mesh_id == m) {
                let n = Mat4::from_mat3(glam::Mat3::from_mat4(d.model).inverse().transpose()).to_cols_array_2d();
                raws.push(InstanceRaw { model: d.model.to_cols_array_2d(), normal: [n[0], n[1], n[2]], color: d.color });
            }
            ranges.push(start..raws.len() as u32);
        }
        if raws.len() > self.inst_cap {
            self.inst_cap = raws.len().next_power_of_two();
            self.inst = inst_buffer(&self.device, self.inst_cap);
        }
        if !raws.is_empty() { self.queue.write_buffer(&self.inst, 0, bytemuck::cast_slice(&raws)); }
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: (SKY[0] as f64).powf(2.2), g: (SKY[1] as f64).powf(2.2), b: (SKY[2] as f64).powf(2.2), a: 1.0 }), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bg, &[]);
            pass.set_vertex_buffer(1, self.inst.slice(..));
            for (m, r) in self.meshes.iter().zip(ranges) {
                if r.is_empty() { continue; }
                pass.set_vertex_buffer(0, m.vbuf.slice(..));
                pass.set_index_buffer(m.ibuf.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..m.count, 0, r);
            }
        }
        self.queue.submit(Some(enc.finish()));
    }
}

pub struct Renderer { surface: wgpu::Surface<'static>, config: wgpu::SurfaceConfiguration, pub scene: Scene, pub camera: Camera }

impl Renderer {
    pub fn new(window: Arc<Window>) -> Self {
        let size = window.inner_size();
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window).expect("surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() })).expect("no GPU adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default(), None)).expect("device");
        let (w, h) = (size.width.max(1), size.height.max(1));
        let mut config = surface.get_default_config(&adapter, w, h).expect("config");
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let scene = Scene::new(device, queue, config.format, w, h);
        Self { surface, config, scene, camera: Camera::new(w as f32 / h as f32) }
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 { return; }
        self.config.width = w; self.config.height = h;
        self.surface.configure(&self.scene.device, &self.config);
        self.scene.resize(w, h);
        self.camera.aspect = w as f32 / h as f32;
    }
    pub fn render(&mut self, items: &[DrawItem]) {
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(_) => { self.surface.configure(&self.scene.device, &self.config); return; }
        };
        let view = frame.texture.create_view(&Default::default());
        self.scene.draw(&view, &self.camera, items);
        frame.present();
    }
}

/// Render one frame offscreen and save it as PNG. Works on software adapters (lavapipe/llvmpipe).
pub fn screenshot(path: &str, w: u32, h: u32, cam: &Camera, items: &[DrawItem]) -> Result<String, String> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok_or("no adapter (install a Vulkan/GL driver, e.g. Mesa lavapipe)")?;
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default(), None)).map_err(|e| e.to_string())?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shot"), size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
    });
    let mut scene = Scene::new(device, queue, format, w, h);
    scene.draw(&tex.create_view(&Default::default()), cam, items);
    let row = (w * 4).div_ceil(256) * 256;
    let buf = scene.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = scene.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
    scene.queue.submit(Some(enc.finish()));
    let slice = buf.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    scene.device.poll(wgpu::Maintain::Wait);
    let data = slice.get_mapped_range();
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as usize { px.extend_from_slice(&data[y * row as usize..y * row as usize + (w * 4) as usize]); }
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    enc.set_color(png::ColorType::Rgba); enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut wr| wr.write_image_data(&px)).map_err(|e| e.to_string())?;
    Ok(format!("{} ({:?})", info.name, info.backend))
}
