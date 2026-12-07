//! Diffuse-only screen-space skin transport. All targets are linear HDR; specular and pigment remain sharp.
#[cfg(test)] use crate::renderer::PostGlobals;

#[cfg(test)] pub const PROFILE_VARIANCE: [f32; 6] = [0.0064, 0.0484, 0.187, 0.567, 1.99, 7.41];
#[cfg(test)] pub const PROFILE_WEIGHTS: [[f32; 3]; 6] = [
    [0.233, 0.455, 0.649], [0.100, 0.336, 0.344], [0.118, 0.198, 0.0],
    [0.113, 0.007, 0.007], [0.358, 0.004, 0.0], [0.078, 0.0, 0.0],
];
/// RGB kernel at a distance measured in millimetres. Red has a wider diffusion footprint.
#[cfg(test)] pub fn profile(distance_mm: f32) -> glam::Vec3 {
    PROFILE_VARIANCE.iter().zip(PROFILE_WEIGHTS).map(|(v,w)| {
        glam::Vec3::from(w) * (-distance_mm * distance_mm / (2.0*v)).exp() / (std::f32::consts::TAU*v).sqrt()
    }).sum()
}
pub fn settings() -> [f32; 4] {
    let number = |name: &str, fallback: f32, min: f32, max: f32| crate::envx::var(name).ok()
        .and_then(|v|v.parse::<f32>().ok()).filter(|v|v.is_finite()).unwrap_or(fallback).clamp(min,max);
    [number("SAILOR_SSS_RADIUS_MM", 3.0, 0.1, 12.0), number("SAILOR_SSS_STRENGTH", 0.8, 0.0, 1.0),
        if crate::envx::var("SAILOR_SSS").as_deref()==Ok("0") {0.0} else {1.0},
        if crate::envx::var("SAILOR_REFRACTION").as_deref()==Ok("0") {0.0} else {1.0}]
}
const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
fn view(device: &wgpu::Device, name: &str, w:u32,h:u32) -> wgpu::TextureView {
    device.create_texture(&wgpu::TextureDescriptor {label:Some(name),size:wgpu::Extent3d {width:w.max(1),height:h.max(1),depth_or_array_layers:1},
        mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:HDR,
        usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]}).create_view(&Default::default())
}
pub struct Transport {
    pub irradiance: wgpu::TextureView, pub albedo: wgpu::TextureView, pub opaque: wgpu::TextureView,
    pub optical_layout: wgpu::BindGroupLayout, pub optical_bg: wgpu::BindGroup,
    horizontal:wgpu::TextureView, vertical:wgpu::TextureView,
    groups:Vec<wgpu::BindGroup>, pipelines:Vec<wgpu::RenderPipeline>,
}
fn texture_entry(binding:u32,depth:bool)->wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {binding,visibility:wgpu::ShaderStages::FRAGMENT,count:None,
        ty:wgpu::BindingType::Texture {sample_type:if depth {wgpu::TextureSampleType::Depth} else {wgpu::TextureSampleType::Float {filterable:false}},
            view_dimension:wgpu::TextureViewDimension::D2,multisampled:false}}
}
fn group(device:&wgpu::Device,layout:&wgpu::BindGroupLayout,frame:&wgpu::TextureView,input:&wgpu::TextureView,
    albedo:&wgpu::TextureView,depth:&wgpu::TextureView,post:&wgpu::Buffer,original:&wgpu::TextureView)->wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {label:Some("skin transport inputs"),layout,entries:&[
        wgpu::BindGroupEntry {binding:0,resource:wgpu::BindingResource::TextureView(frame)},
        wgpu::BindGroupEntry {binding:1,resource:wgpu::BindingResource::TextureView(input)},
        wgpu::BindGroupEntry {binding:2,resource:wgpu::BindingResource::TextureView(albedo)},
        wgpu::BindGroupEntry {binding:3,resource:wgpu::BindingResource::TextureView(depth)},
        wgpu::BindGroupEntry {binding:4,resource:post.as_entire_binding()},
        wgpu::BindGroupEntry {binding:5,resource:wgpu::BindingResource::TextureView(original)},
    ]})
}
impl Transport {
    pub fn new(device:&wgpu::Device,w:u32,h:u32,hdr:&wgpu::TextureView,depth:&wgpu::TextureView,post:&wgpu::Buffer)->Self {
        let layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {label:Some("diffuse transport"),entries:&[
            texture_entry(0,false),texture_entry(1,false),texture_entry(2,false),texture_entry(3,true),
            wgpu::BindGroupLayoutEntry {binding:4,visibility:wgpu::ShaderStages::FRAGMENT,count:None,
                ty:wgpu::BindingType::Buffer {ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None}},texture_entry(5,false)]});
        let optical_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {label:Some("opaque optical snapshot"),entries:&[
            texture_entry(0,false),texture_entry(1,true),texture_entry(2,false)]});
        let irradiance=view(device,"skin irradiance",w,h);let albedo=view(device,"skin pigment and thickness",w,h);
        let opaque=view(device,"diffused opaque snapshot",w,h);let horizontal=view(device,"horizontal skin transport",w,h);
        let vertical=view(device,"vertical skin transport",w,h);
        let optical_bg=device.create_bind_group(&wgpu::BindGroupDescriptor {label:Some("eye ray inputs"),layout:&optical_layout,entries:&[
            wgpu::BindGroupEntry {binding:0,resource:wgpu::BindingResource::TextureView(&opaque)},
            wgpu::BindGroupEntry {binding:1,resource:wgpu::BindingResource::TextureView(depth)},
            wgpu::BindGroupEntry {binding:2,resource:wgpu::BindingResource::TextureView(&albedo)}]});
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor {label:Some("screen-space diffusion"),source:wgpu::ShaderSource::Wgsl(include_str!("subsurface.wgsl").into())});
        let pl=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {label:None,bind_group_layouts:&[&layout],push_constant_ranges:&[]});
        let pipelines=["blur_horizontal","blur_vertical","composite","copy_opaque"].iter().map(|entry|
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {label:Some(entry),layout:Some(&pl),
                vertex:wgpu::VertexState {module:&shader,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[]},
                fragment:Some(wgpu::FragmentState {module:&shader,entry_point:Some(entry),compilation_options:Default::default(),
                    targets:&[Some(wgpu::ColorTargetState {format:HDR,blend:None,write_mask:wgpu::ColorWrites::ALL})]}),
                primitive:Default::default(),depth_stencil:None,multisample:Default::default(),multiview:None,cache:None})).collect();
        let groups=vec![group(device,&layout,hdr,&irradiance,&albedo,depth,post,&irradiance),
            group(device,&layout,hdr,&horizontal,&albedo,depth,post,&irradiance),
            group(device,&layout,hdr,&vertical,&albedo,depth,post,&irradiance),
            group(device,&layout,&opaque,&vertical,&albedo,depth,post,&irradiance)];
        Self {irradiance,albedo,opaque,optical_layout,optical_bg,horizontal,vertical,groups,pipelines}
    }
    pub fn resize(&mut self,device:&wgpu::Device,w:u32,h:u32,hdr:&wgpu::TextureView,depth:&wgpu::TextureView,post:&wgpu::Buffer) {
        // Rebuild layouts/resources together so no stale resized attachment survives in a bind group.
        *self=Self::new(device,w,h,hdr,depth,post);
    }
    pub fn encode(&self,encoder:&mut wgpu::CommandEncoder,hdr:&wgpu::TextureView) {
        for (i,dest) in [&self.horizontal,&self.vertical,&self.opaque,hdr].iter().enumerate() {
            let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor {label:Some("skin transport"),
                color_attachments:&[Some(wgpu::RenderPassColorAttachment {view:dest,resolve_target:None,
                    ops:wgpu::Operations {load:wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),store:wgpu::StoreOp::Store}})],..Default::default()});
            pass.set_pipeline(&self.pipelines[i]);pass.set_bind_group(0,&self.groups[i],&[]);pass.draw(0..3,0..1);
        }
    }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn skin_profile_preserves_each_colour_channel_energy() {
        let sum=PROFILE_WEIGHTS.iter().map(|w|glam::Vec3::from(*w)).sum::<glam::Vec3>();
        assert!((sum-glam::Vec3::ONE).abs().max_element()<0.00001);
    }
    #[test] fn red_skin_transport_travels_further_than_blue() {
        let p=profile(2.0);assert!(p.x>p.y*5.0 && p.y>p.z && p.is_finite());
    }
    #[test] fn post_transport_layout_is_gpu_aligned() {assert_eq!(std::mem::size_of::<PostGlobals>()%16,0);}
    #[test] fn transport_pipelines_compile_and_resize_on_a_real_adapter() {
        let instance=wgpu::Instance::default();
        let adapter=pollster::block_on(instance.request_adapter(&Default::default())).expect("Vulkan test adapter");
        let (device,_)=pollster::block_on(adapter.request_device(&Default::default(),None)).expect("test device");
        device.set_device_lost_callback(|reason,message|eprintln!("transport device lost {reason:?}: {message}"));
        let hdr=view(&device,"test scene",64,64);
        let depth=device.create_texture(&wgpu::TextureDescriptor {label:None,size:wgpu::Extent3d {width:64,height:64,depth_or_array_layers:1},
            mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,
            usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::RENDER_ATTACHMENT,view_formats:&[]}).create_view(&Default::default());
        let post=device.create_buffer(&wgpu::BufferDescriptor {label:None,size:std::mem::size_of::<PostGlobals>() as u64,
            usage:wgpu::BufferUsages::UNIFORM,mapped_at_creation:false});
        let mut transport=Transport::new(&device,64,64,&hdr,&depth,&post);
        transport.resize(&device,32,32,&hdr,&depth,&post);
        assert_eq!(transport.pipelines.len(),4);
    }
}
#[cfg(test)] #[path="subsurface_gpu_tests.rs"] mod gpu_tests;