"use strict";
// Renders generated assets in an isolated, network-blocked browser context and measures what came out.
const fs = require("fs");
const path = require("path");
const { resolveVars } = require("./svg.js");

const LIB3D = fs.readFileSync(path.join(__dirname, "..", "..", "library", "shared", "sailor3d.js"), "utf8");
const TIMEOUT_MS = Number(process.env.SAILOR_RENDER_TIMEOUT_MS || 25000);

// Runs inside the page. Measures a canvas: coverage, framing, centering, color and tonal range.
const ANALYZE = `
window.__analyze=function(cv){
  var W=cv.width,H=cv.height,d=cv.getContext('2d').getImageData(0,0,W,H).data,n=W*H,cov=0,minx=W,miny=H,maxx=-1,maxy=-1,edge=0,sx=0,sy=0,sa=0,op=0,sl=0,sl2=0,sr=0,sg=0,sb=0,hue=[0,0,0,0,0,0,0,0,0,0,0,0],sat=0;
  for(var y=0;y<H;y++)for(var x=0;x<W;x++){var i=(y*W+x)*4,a=d[i+3];
    if(a>20){cov++;if(x<minx)minx=x;if(x>maxx)maxx=x;if(y<miny)miny=y;if(y>maxy)maxy=y;if(x<2||y<2||x>=W-2||y>=H-2)edge++;sx+=x*a;sy+=y*a;sa+=a}
    if(a>200){op++;var r=d[i],g=d[i+1],b=d[i+2],l=(.2126*r+.7152*g+.0722*b)/255;sl+=l;sl2+=l*l;sr+=r;sg+=g;sb+=b;
      var mx=Math.max(r,g,b),mn=Math.min(r,g,b),s=mx?(mx-mn)/mx:0;if(s>.22&&mx>50){var h;if(mx===r)h=((g-b)/(mx-mn)+6)%6;else if(mx===g)h=(b-r)/(mx-mn)+2;else h=(r-g)/(mx-mn)+4;hue[Math.floor(h*2)%12]++;sat+=s}}}
  var m=op?sl/op:0,sd=op?Math.sqrt(Math.max(0,sl2/op-m*m)):0,hues=0;for(var k=0;k<12;k++)if(op&&hue[k]/op>.02)hues++;
  return {size:W,coverage:cov/n,bbox:cov?[minx/W,miny/H,(maxx+1)/W,(maxy+1)/H]:[0,0,0,0],edgePx:edge,cx:sa?(sx/sa)/W:.5,cy:sa?(sy/sa)/H:.5,opaque:op/n,
    meanRGB:op?[Math.round(sr/op),Math.round(sg/op),Math.round(sb/op)]:[0,0,0],lum:m,lumStd:sd,hues:hues};
};`;

async function isolated(browser, fn) {
  const ctx = await browser.newContext({ viewport: { width: 320, height: 320 } });
  await ctx.route("**/*", r => r.abort());
  const page = await ctx.newPage();
  let timer;
  try {
    await page.setContent("<!doctype html><html><body style='margin:0;background:transparent'></body></html>");
    await page.addScriptTag({ content: ANALYZE });
    return await Promise.race([fn(page), new Promise((_, rej) => { timer = setTimeout(() => rej(new Error("render timed out after " + TIMEOUT_MS / 1000 + "s (an endless loop or a model that is far too heavy)")), TIMEOUT_MS); })]);
  } finally { clearTimeout(timer); ctx.close().catch(() => {}); }
}

// 2D: rasterize a validated SVG fragment (viewBox 0 0 64 64) with concrete palette colors.
async function renderSvg(browser, fragment, palette, opts = {}) {
  const sizes = opts.sizes || [256, 48, 24], bg = opts.bg || palette.bg;
  const svgText = size => '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="' + size + '" height="' + size + '">' + resolveVars(fragment, palette) + "</svg>";
  return isolated(browser, async page => page.evaluate(async ({ sizes, bg, texts }) => {
    function load(svg) { return new Promise((res, rej) => { const im = new Image(); im.onload = () => res(im); im.onerror = () => rej(new Error("the browser could not draw this SVG (check path data and gradients)")); im.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg); }); }
    const out = [];
    for (let i = 0; i < sizes.length; i++) {
      const s = sizes[i], im = await load(texts[i]), cv = document.createElement("canvas"); cv.width = s; cv.height = s; cv.getContext("2d").drawImage(im, 0, 0, s, s);
      const stats = window.__analyze(cv), comp = document.createElement("canvas"); comp.width = s; comp.height = s; const c = comp.getContext("2d"); c.fillStyle = bg; c.fillRect(0, 0, s, s); c.drawImage(cv, 0, 0);
      out.push({ size: s, stats, png: cv.toDataURL("image/png"), onBg: comp.toDataURL("image/png") });
    }
    return out;
  }, { sizes, bg, texts: sizes.map(svgText) }));
}

// 3D: run model code and render several views.
async function render3d(browser, code, palette, opts = {}) {
  const views = opts.views || ["three-quarter"], size = opts.size || 256, bg = opts.bg || palette.bg;
  return isolated(browser, async page => {
    await page.addScriptTag({ content: LIB3D });
    return page.evaluate(({ code, palette, size, views, bg }) => {
      const t0 = performance.now(); let scene;
      try { scene = Sailor3D.run(code, palette, size); } catch (e) { return { error: e.message }; }
      const out = [];
      for (const v of views) {
        let r; try { r = scene.render({ view: v }); } catch (e) { return { error: "render failed: " + e.message }; }
        const stats = window.__analyze(r.canvas), comp = document.createElement("canvas"); comp.width = size; comp.height = size; const c = comp.getContext("2d"); c.fillStyle = bg; c.fillRect(0, 0, size, size); c.drawImage(r.canvas, 0, 0);
        out.push({ view: v, stats, png: r.dataURL, onBg: comp.toDataURL("image/png") });
      }
      return { views: out, tris: scene.mesh.tris, bounds: scene.mesh.max.map((m, i) => +(m - scene.mesh.min[i]).toFixed(3)), ms: Math.round(performance.now() - t0) };
    }, { code, palette, size, views, bg });
  });
}

module.exports = { renderSvg, render3d };
