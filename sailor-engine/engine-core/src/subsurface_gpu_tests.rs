//! Actual render/readback assertions, not shader-source snapshots. Requires a Vulkan adapter (lavapipe is supported).
use super::*;
use wgpu::util::DeviceExt;
fn half(v:u16)->f32 {
    let sign=if v&0x8000==0 {1.0} else {-1.0};let e=(v>>10)&31;let m=v&1023;
    if e==0 {sign*(m as f32/1024.0)*2.0f32.powi(-14)}
    else if e==31 {if m==0 {sign*f32::INFINITY} else {f32::NAN}}
    else {sign*(1.0+m as f32/1024.0)*2.0f32.powi(e as i32-15)}
}
fn fixture()->Vec<[f32;4]> {
    let instance=wgpu::Instance::default();
    let adapter=pollster::block_on(instance.request_adapter(&Default::default())).expect("Vulkan test adapter");
    let (device,queue)=pollster::block_on(adapter.request_device(&Default::default(),None)).expect("test device");
    let hdr=device.create_texture(&wgpu::TextureDescriptor {label:Some("readback fixture"),size:wgpu::Extent3d {width:64,height:64,depth_or_array_layers:1},
        mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:HDR,
        usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_SRC,view_formats:&[]});
    let frame=hdr.create_view(&Default::default());
    let depth=device.create_texture(&wgpu::TextureDescriptor {label:None,size:wgpu::Extent3d {width:64,height:64,depth_or_array_layers:1},
        mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,
        usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::RENDER_ATTACHMENT,view_formats:&[]}).create_view(&Default::default());
    let projection=glam::Mat4::perspective_rh(0.8,1.0,0.01,10.0);
    let pg=PostGlobals {inv_view_proj:projection.inverse().to_cols_array_2d(),view_proj:projection.to_cols_array_2d(),
        sun_dir:[0.0;4],eye:[0.0,0.0,0.0,1.0],ao:[0.0;4],transport:[3.0,1.0,1.0,1.0],prev_view_proj:projection.to_cols_array_2d(),lens:[1.0,0.0,0.0,0.0]};
    let post=device.create_buffer_init(&wgpu::util::BufferInitDescriptor {label:None,contents:bytemuck::bytes_of(&pg),usage:wgpu::BufferUsages::UNIFORM});
    let transport=Transport::new(&device,64,64,&frame,&depth,&post);
    let source=r#"
        @vertex fn vs(@builtin(vertex_index) i:u32)->@builtin(position) vec4<f32>{return vec4<f32>(f32((i<<1u)&2u)*2.0-1.0,f32(i&2u)*2.0-1.0,0.5,1.0);}
        struct O {@location(0) c:vec4<f32>,@location(1) d:vec4<f32>,@location(2) a:vec4<f32>};
        @fragment fn fs(@builtin(position) p:vec4<f32>)->O {
            var o:O;let light=select(0.0,1.0,p.x>=32.0);let skin=p.x<48.0;
            let spec=select(0.0,2.0,p.x>=15.0 && p.x<17.0);
            o.c=vec4<f32>(vec3<f32>(light+spec),1.0);o.d=vec4<f32>(vec3<f32>(light),1.0);
            o.a=vec4<f32>(1.0,1.0,1.0,select(0.0,3.0,skin));return o;
        }"#;
    let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor {label:Some("transport fixture"),source:wgpu::ShaderSource::Wgsl(source.into())});
    let pipeline=device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {label:None,layout:None,
        vertex:wgpu::VertexState {module:&shader,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[]},
        fragment:Some(wgpu::FragmentState {module:&shader,entry_point:Some("fs"),compilation_options:Default::default(),targets:&[const {Some(wgpu::ColorTargetState {format:HDR,blend:None,write_mask:wgpu::ColorWrites::ALL})};3]}),
        primitive:Default::default(),depth_stencil:Some(wgpu::DepthStencilState {format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:true,depth_compare:wgpu::CompareFunction::Always,stencil:Default::default(),bias:Default::default()}),multisample:Default::default(),multiview:None,cache:None});
    let mut enc=device.create_command_encoder(&Default::default());
    {let attachments=[&frame,&transport.irradiance,&transport.albedo].map(|v|Some(wgpu::RenderPassColorAttachment {view:v,resolve_target:None,ops:wgpu::Operations {load:wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),store:wgpu::StoreOp::Store}}));
        let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor {label:None,color_attachments:&attachments,
            depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment {view:&depth,depth_ops:Some(wgpu::Operations {load:wgpu::LoadOp::Clear(0.5),store:wgpu::StoreOp::Store}),stencil_ops:None}),..Default::default()});
        pass.set_pipeline(&pipeline);pass.draw(0..3,0..1);}
    transport.encode(&mut enc,&frame);
    let buffer=device.create_buffer(&wgpu::BufferDescriptor {label:None,size:64*64*8,usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false});
    enc.copy_texture_to_buffer(wgpu::TexelCopyTextureInfo {texture:&hdr,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
        wgpu::TexelCopyBufferInfo {buffer:&buffer,layout:wgpu::TexelCopyBufferLayout {offset:0,bytes_per_row:Some(64*8),rows_per_image:Some(64)}},wgpu::Extent3d {width:64,height:64,depth_or_array_layers:1});
    queue.submit(Some(enc.finish()));let slice=buffer.slice(..);let (tx,rx)=std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read,move |v|{let _=tx.send(v);});device.poll(wgpu::Maintain::Wait);rx.recv().unwrap().unwrap();
    let bytes=slice.get_mapped_range();bytes.chunks_exact(8).map(|b|std::array::from_fn(|c|half(u16::from_le_bytes([b[c*2],b[c*2+1]])))).collect()
}
#[test] fn skin_diffusion_changes_irradiance_but_keeps_specular_and_non_skin_sharp() {
    let image=fixture();let at=|x:usize|image[32*64+x];
    assert!(image.iter().flatten().all(|v|v.is_finite()));
    let shadow=at(30);assert!(shadow[0]>shadow[2]+0.005 && shadow[0]>0.01,"RGB diffusion {shadow:?}");
    assert!((at(16)[0]-2.0).abs()<0.001,"specular is never diffused: {:?}",at(16));
    assert_eq!(at(50),[1.0,1.0,1.0,1.0],"non-skin is never diffused");
}