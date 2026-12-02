/* Sailor FX — shared post-processing + sky for every Three.js (Studio) game.
 * HDR scene target -> 3-level bloom -> ACES filmic -> grade -> vignette/speed rush/grain, plus a procedural sky dome.
 * Usage:  const fx = SailorFX.create(renderer, scene, camera, { low: true|false });
 *         each frame: fx.update({ time, speed01, shake, flash, pulse }); fx.render();
 * Games never write shaders; this is the one place the look is tuned. (No dependencies beyond THREE.) */
(function (root) {
  "use strict";
  var T = root.THREE; if (!T) { root.SailorFX = null; return; }
  var clamp = function (v, a, b) { return Math.max(a, Math.min(b, v)); };
  function create(renderer, scene, camera, opts) {
    opts = opts || {}; var LOW = !!opts.low, POST = opts.post !== false;
const HDRT = () => ({ type: T.HalfFloatType, format: T.RGBAFormat, minFilter: T.LinearFilter, magFilter: T.LinearFilter, depthBuffer: false });
let rtScene, bloomA = [], bloomB = [];
const fsGeo = new T.BufferGeometry(); fsGeo.setAttribute("position", new T.Float32BufferAttribute([-1, -1, 0, 3, -1, 0, -1, 3, 0], 3)); fsGeo.setAttribute("uv", new T.Float32BufferAttribute([0, 0, 2, 0, 0, 2], 2));
const fsCam = new T.OrthographicCamera(-1, 1, 1, -1, 0, 1), fsScene = new T.Scene(), fsMesh = new T.Mesh(fsGeo); fsMesh.frustumCulled = false; fsScene.add(fsMesh);
const VS = "varying vec2 vUv;void main(){vUv=uv;gl_Position=vec4(position.xy,0.,1.);}";
const matBright = new T.ShaderMaterial({ uniforms: { t: { value: null }, thr: { value: 1.0 } }, vertexShader: VS, depthTest: false, depthWrite: false, fragmentShader: "uniform sampler2D t;uniform float thr;varying vec2 vUv;void main(){vec3 c=texture2D(t,vUv).rgb;float l=max(c.r,max(c.g,c.b));float k=smoothstep(thr,thr+.8,l);gl_FragColor=vec4(c*k,1.);}" });
const matCopy = new T.ShaderMaterial({ uniforms: { t: { value: null } }, vertexShader: VS, depthTest: false, depthWrite: false, fragmentShader: "uniform sampler2D t;varying vec2 vUv;void main(){gl_FragColor=vec4(texture2D(t,vUv).rgb,1.);}" });
    const matBlur = new T.ShaderMaterial({ uniforms: { t: { value: null }, dir: { value: new T.Vector2() } }, vertexShader: VS, depthTest: false, depthWrite: false, fragmentShader: "uniform sampler2D t;uniform vec2 dir;varying vec2 vUv;void main(){vec3 c=texture2D(t,vUv).rgb*.2270;c+=(texture2D(t,vUv+dir*1.3846).rgb+texture2D(t,vUv-dir*1.3846).rgb)*.3162;c+=(texture2D(t,vUv+dir*3.2308).rgb+texture2D(t,vUv-dir*3.2308).rgb)*.0702;gl_FragColor=vec4(c,1.);}" });
const matComp = new T.ShaderMaterial({ uniforms: { scene: { value: null }, b1: { value: null }, b2: { value: null }, b3: { value: null }, time: { value: 0 }, speed: { value: 0 }, shake: { value: 0 }, flash: { value: 0 }, bloom: { value: .55 }, aspect: { value: 1 }, pulse: { value: 0 } }, vertexShader: VS, depthTest: false, depthWrite: false,
  fragmentShader: `uniform sampler2D scene,b1,b2,b3;uniform float time,speed,shake,flash,bloom,aspect,pulse;varying vec2 vUv;
  vec3 aces(vec3 x){return clamp((x*(2.51*x+.03))/(x*(2.43*x+.59)+.14),0.,1.);}
  float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
  void main(){vec2 uv=vUv,c=uv-.5;float r=length(c*vec2(aspect,1.));
    // chromatic aberration + radial speed blur grow with speed / shake
    float ab=.0007+shake*.0025+speed*.0006;vec2 dir=normalize(c+1e-5);
    vec3 col;float rush=speed*.012*smoothstep(.2,.8,r);
    col.r=texture2D(scene,uv-dir*(ab+rush)).r;col.g=texture2D(scene,uv-dir*rush).g;col.b=texture2D(scene,uv+dir*(ab-rush)).b;
    vec3 bl=texture2D(b1,uv).rgb*.5+texture2D(b2,uv).rgb*.35+texture2D(b3,uv).rgb*.3;col+=bl*bloom;
    col*=1.0+pulse*.35;
    col=aces(col*1.35);
    // grade: warm highlights, cool shadows, punchy contrast, saturation
    float l=dot(col,vec3(.2126,.7152,.0722));col=mix(col*vec3(.92,.98,1.08),col*vec3(1.06,1.0,.9),smoothstep(.2,.8,l));
    col=mix(vec3(l),col,1.08);
    // speed streaks near the edges
    float ang=atan(c.y,c.x);float st=hash(vec2(floor(ang*40.),floor(time*18.)));col+=vec3(st>.93?1.:0.)*speed*.06*smoothstep(.35,.75,r);
    col*=1.0-smoothstep(.5,1.1,r)*(.22+speed*.1);
    col=mix(col,vec3(1.,.15,.1),flash*smoothstep(.25,.9,r)*.6);
    col+= (hash(uv*vec2(1237.,911.)+time)-.5)*.012; // film grain / dither
    gl_FragColor=vec4(pow(max(col,0.),vec3(1./2.2)),1.);}` });
function makeTargets(w, h) {
  const S = LOW ? 2 : 4; rtScene && rtScene.dispose(); bloomA.concat(bloomB).forEach(t => t.dispose());
  rtScene = new T.WebGLRenderTarget(w, h, Object.assign(HDRT(), { depthBuffer: true, samples: LOW ? 2 : 4 })); bloomA = []; bloomB = [];
  for (const d of [4, 8, 16]) { const bw = Math.max(2, w / d | 0), bh = Math.max(2, h / d | 0); bloomA.push(new T.WebGLRenderTarget(bw, bh, HDRT())); bloomB.push(new T.WebGLRenderTarget(bw, bh, HDRT())); }
}
function fsPass(m, target) { fsMesh.material = m; renderer.setRenderTarget(target); renderer.render(fsScene, fsCam); }
function renderPost() {
  const sz = renderer.getDrawingBufferSize(new T.Vector2()); if (!rtScene || rtScene.width !== sz.x) makeTargets(sz.x, sz.y);
  renderer.setRenderTarget(rtScene); renderer.render(scene, camera);
  matBright.uniforms.t.value = rtScene.texture; fsPass(matBright, bloomA[0]);
  for (let i = 0; i < 3; i++) {
    if (i > 0) { matBlur.uniforms.t.value = bloomA[i - 1].texture; matBlur.uniforms.dir.value.set(0, 0); matCopy.uniforms.t.value = bloomA[i - 1].texture; fsPass(matCopy, bloomA[i]); }
    const w = bloomA[i].width, h = bloomA[i].height;
    matBlur.uniforms.t.value = bloomA[i].texture; matBlur.uniforms.dir.value.set(1 / w, 0); fsPass(matBlur, bloomB[i]);
    matBlur.uniforms.t.value = bloomB[i].texture; matBlur.uniforms.dir.value.set(0, 1 / h); fsPass(matBlur, bloomA[i]);
  }
  const u = matComp.uniforms; u.scene.value = rtScene.texture; u.b1.value = bloomA[0].texture; u.b2.value = bloomA[1].texture; u.b3.value = bloomA[2].texture;
  u.aspect.value = sz.x / sz.y; fsPass(matComp, null);
}
if (POST) { renderer.toneMapping = T.NoToneMapping; }
// sky dome: gradient, sun glow and soft clouds
const skyMat = new T.ShaderMaterial({ side: T.BackSide, depthWrite: false, fog: false, uniforms: { time: { value: 0 }, topC: { value: new T.Vector3(.06, .30, .85) }, horC: { value: new T.Vector3(.62, .82, 1.0) }, sunDir: { value: new T.Vector3(.5, .55, .35).normalize() } }, vertexShader: "varying vec3 vP;void main(){vP=position;gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}",
  fragmentShader: `varying vec3 vP;uniform float time;uniform vec3 sunDir,topC,horC;
  float h(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5);}float n(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y);}
  float fbm(vec2 p){float a=.5,s=0.;for(int i=0;i<4;i++){s+=a*n(p);p*=2.;a*=.5;}return s;}
  void main(){vec3 d=normalize(vP);float y=clamp(d.y,0.,1.);vec3 top=topC,hor=horC;vec3 c=mix(hor,top,pow(y,.55));
  float sd=max(dot(d,sunDir),0.);c+=vec3(1.,.82,.5)*(pow(sd,8.)*.25+pow(sd,200.)*2.5);
  if(d.y>0.){vec2 p=d.xz/(d.y+.25)*1.6+vec2(time*.012,0.);float cl=smoothstep(.5,.85,fbm(p));c=mix(c,vec3(1.),cl*.85*smoothstep(0.,.25,d.y));}
  gl_FragColor=vec4(c*.62,1.);}` });
const sky = new T.Mesh(new T.SphereGeometry(150, 24, 12), skyMat); sky.renderOrder = -1; scene.add(sky); scene.background = null;


    function update(o) {
      skyMat.uniforms.time.value = o.time || 0; sky.position.copy(camera.position);
      var u = matComp.uniforms; u.time.value = o.time || 0; u.speed.value = clamp(o.speed01 || 0, 0, 1); u.shake.value = o.shake || 0; u.flash.value = o.flash || 0; u.pulse.value = o.pulse || 0;
    }
    function render() { if (POST) renderPost(); else renderer.render(scene, camera); }
    function setSky(o) { if (o.top) skyMat.uniforms.topC.value.set(o.top[0], o.top[1], o.top[2]); if (o.hor) skyMat.uniforms.horC.value.set(o.hor[0], o.hor[1], o.hor[2]); }
    return { setSky: setSky, update: update, render: render, sky: sky, sunDir: skyMat.uniforms.sunDir.value, setBloom: function (v) { matComp.uniforms.bloom.value = v; } };
  }
  root.SailorFX = { create: create };
})(typeof window !== "undefined" ? window : globalThis);
