struct Post { inv_view_proj: mat4x4<f32>, view_proj: mat4x4<f32>, sun_dir: vec4<f32>, eye: vec4<f32>, ao: vec4<f32>, transport: vec4<f32> };
@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var irradiance: texture_2d<f32>;
@group(0) @binding(2) var pigment: texture_2d<f32>;
@group(0) @binding(3) var depth_map: texture_depth_2d;
@group(0) @binding(4) var<uniform> post: Post;
@group(0) @binding(5) var original: texture_2d<f32>;
@vertex fn vs(@builtin(vertex_index) i:u32)->@builtin(position) vec4<f32> {
    return vec4<f32>(f32((i<<1u)&2u)*2.0-1.0,f32(i&2u)*2.0-1.0,0.0,1.0);
}
fn world(p:vec2<i32>,size:vec2<i32>)->vec3<f32> {
    let uv=(vec2<f32>(p)+0.5)/vec2<f32>(size);
    let q=post.inv_view_proj*vec4<f32>(uv*vec2<f32>(2.0,-2.0)+vec2<f32>(-1.0,1.0),textureLoad(depth_map,p,0),1.0);
    return q.xyz/q.w;
}
fn profile(x:f32)->vec3<f32> {
    let xx=x*x;
    return vec3<f32>(0.233,0.455,0.649)*exp(-xx/0.0128)/0.20053
        +vec3<f32>(0.100,0.336,0.344)*exp(-xx/0.0968)/0.55146
        +vec3<f32>(0.118,0.198,0.0)*exp(-xx/0.374)/1.08397
        +vec3<f32>(0.113,0.007,0.007)*exp(-xx/1.134)/1.88749
        +vec3<f32>(0.358,0.004,0.0)*exp(-xx/3.98)/3.53603
        +vec3<f32>(0.078,0.0,0.0)*exp(-xx/14.82)/6.82336;
}
fn blur(p:vec2<i32>,axis:vec2<f32>)->vec4<f32> {
    let size=vec2<i32>(textureDimensions(irradiance));let centre=textureLoad(irradiance,p,0);
    let mask=textureLoad(pigment,p,0).a;
    if(mask<=0.0 || post.transport.z<0.5){return centre;}
    let at=world(p,size);let dist=max(distance(at,post.eye.xyz),0.01);
    let projection=length(vec3<f32>(post.view_proj[0][1],post.view_proj[1][1],post.view_proj[2][1]));
    let radius_m=post.transport.x*0.001;
    let radius_px=clamp(radius_m*projection*f32(size.y)*0.5/dist,0.5,48.0);
    var sum=vec3<f32>(0.0);var norm=vec3<f32>(0.0);
    // 25 quadrature samples, independently normalized RGB. Centre gets the high-frequency Gaussian mass.
    for(var k=-12;k<=12;k++){
        let x=f32(k)/12.0;let q=clamp(p+vec2<i32>(round(axis*x*radius_px)),vec2<i32>(0),size-1);
        let m=textureLoad(pigment,q,0).a;
        if(m<=0.0){continue;}
        let delta=world(q,size)-at;
        let range=exp(-max(length(delta)-radius_m,0.0)*1000.0);
        let thickness=exp(-abs(m-mask)*0.2);
        let weight=profile(x*3.0)*range*thickness;
        sum+=textureLoad(irradiance,q,0).rgb*weight;norm+=weight;
    }
    return vec4<f32>(sum/max(norm,vec3<f32>(0.00001)),centre.a);
}
@fragment fn blur_horizontal(@builtin(position) p:vec4<f32>)->@location(0) vec4<f32>{return blur(vec2<i32>(p.xy),vec2<f32>(1.0,0.0));}
@fragment fn blur_vertical(@builtin(position) p:vec4<f32>)->@location(0) vec4<f32>{return blur(vec2<i32>(p.xy),vec2<f32>(0.0,1.0));}
@fragment fn composite(@builtin(position) p:vec4<f32>)->@location(0) vec4<f32>{
    let q=vec2<i32>(p.xy);let c=textureLoad(frame,q,0);let a=textureLoad(pigment,q,0);
    if(a.a<=0.0 || post.transport.z<0.5){return c;}
    let delta=textureLoad(irradiance,q,0).rgb-textureLoad(original,q,0).rgb;
    return vec4<f32>(max(c.rgb+a.rgb*delta*post.transport.y,vec3<f32>(0.0)),c.a);
}
@fragment fn copy_opaque(@builtin(position) p:vec4<f32>)->@location(0) vec4<f32>{return textureLoad(frame,vec2<i32>(p.xy),0);}