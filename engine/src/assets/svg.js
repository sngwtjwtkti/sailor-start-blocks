"use strict";
// Strict SVG fragment validator. Generated art ships inside players' games, so only a whitelist of
// drawing elements and attributes is allowed. No scripts, no text, no external references, no styles, no events.
const ELEMENTS = {
  g: 1, path: 1, circle: 1, ellipse: 1, rect: 1, line: 1, polyline: 1, polygon: 1, defs: 1,
  linearGradient: 1, radialGradient: 1, stop: 1, clipPath: 1, mask: 1,
  filter: 1, feGaussianBlur: 1, feOffset: 1, feFlood: 1, feComposite: 1, feMerge: 1, feMergeNode: 1
};
const ATTRS = new Set(["d", "cx", "cy", "r", "rx", "ry", "x", "y", "x1", "y1", "x2", "y2", "width", "height", "points", "transform", "fill", "stroke", "stroke-width",
  "stroke-linecap", "stroke-linejoin", "stroke-miterlimit", "stroke-dasharray", "stroke-dashoffset", "opacity", "fill-opacity", "stroke-opacity", "fill-rule", "clip-rule",
  "id", "offset", "stop-color", "stop-opacity", "gradientUnits", "gradientTransform", "spreadMethod", "fx", "fy", "clip-path", "mask", "maskUnits", "clipPathUnits",
  "filter", "stdDeviation", "dx", "dy", "flood-color", "flood-opacity", "in", "in2", "result", "operator", "filterUnits", "x-sailor"]);
const COLOR = /^(none|currentColor|#[0-9a-fA-F]{3}|#[0-9a-fA-F]{6}|#[0-9a-fA-F]{8}|var\(--(c1|c2|c3|ink|bg|accent|surface)\)|url\(#[A-Za-z][\w-]{0,30}\)|rgba?\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}\s*(,\s*[0-9.]+\s*)?\))$/;
const COLOR_ATTRS = new Set(["fill", "stroke", "stop-color", "flood-color"]);
const URL_ATTRS = new Set(["clip-path", "mask", "filter"]);
const NUMLIST = /^[0-9eE+\-.,\s%]*$/;
const PATHD = /^[MmLlHhVvCcSsQqTtAaZz0-9eE+\-.,\s]*$/;
const TRANSFORM = /^((translate|scale|rotate|skewX|skewY|matrix)\(\s*[0-9eE+\-.,\s]*\)\s*)*$/;
const MAX_BYTES = 14000, MAX_ELEMENTS = 160, MAX_DEPTH = 8;

// Returns { ok, errors, svg, stats }. `svg` is the cleaned fragment with ids namespaced by `ns`.
function validateSvg(input, ns) {
  const errors = []; let src = String(input || "").trim();
  if (!src) return { ok: false, errors: ["the SVG is empty"] };
  src = src.replace(/^<svg[^>]*>/i, "").replace(/<\/svg>\s*$/i, "").trim();
  if (src.length > MAX_BYTES) errors.push("SVG is " + src.length + " bytes; the limit is " + MAX_BYTES + ". Simplify: fewer paths, shorter coordinates (1 decimal at most)");
  if (/<!|<\?|&[a-z#0-9]+;|\bon\w+\s*=|javascript:|<script|<style|<image|<use|<foreignObject|<text|<a[\s>]/i.test(src)) errors.push("contains forbidden markup (comments, entities, scripts, styles, images, text, use or links are not allowed)");
  if (errors.length) return { ok: false, errors };
  const tagRe = /<(\/?)([A-Za-z][A-Za-z0-9]*)((?:\s+[A-Za-z][A-Za-z0-9:-]*="[^"<>]*")*)\s*(\/?)>/g;
  const out = []; const stack = []; const ids = new Set(); const refs = []; let last = 0, m, count = 0, shapes = 0, depthMax = 0;
  while ((m = tagRe.exec(src))) {
    const between = src.slice(last, m.index);
    if (between.trim()) { errors.push("unexpected text or malformed tag near: " + between.trim().slice(0, 40)); break; }
    last = tagRe.lastIndex;
    const closing = m[1] === "/", name = m[2], attrStr = m[3], selfClose = m[4] === "/";
    if (!ELEMENTS[name]) { errors.push("element <" + name + "> is not allowed. Allowed: " + Object.keys(ELEMENTS).join(", ")); break; }
    if (closing) { const top = stack.pop(); if (top !== name) { errors.push("mismatched closing tag </" + name + ">"); break; } out.push("</" + name + ">"); continue; }
    count++; if (count > MAX_ELEMENTS) { errors.push("too many elements (limit " + MAX_ELEMENTS + ")"); break; }
    if (/^(path|circle|ellipse|rect|line|polyline|polygon)$/.test(name)) shapes++;
    const attrs = []; const aRe = /([A-Za-z][A-Za-z0-9:-]*)="([^"<>]*)"/g; let a, seen = new Set();
    while ((a = aRe.exec(attrStr))) {
      const k = a[1], v = a[2];
      if (seen.has(k)) { errors.push("duplicate attribute " + k + " on <" + name + ">"); continue; } seen.add(k);
      if (!ATTRS.has(k)) { errors.push("attribute " + k + " is not allowed on <" + name + ">"); continue; }
      if (k === "d" && !PATHD.test(v)) { errors.push("path data has invalid characters"); continue; }
      if (k === "points" && !NUMLIST.test(v)) { errors.push("points has invalid characters"); continue; }
      if (k === "transform" || k === "gradientTransform") { if (!TRANSFORM.test(v)) { errors.push("transform must use translate, scale, rotate, skewX, skewY or matrix"); continue; } }
      if (COLOR_ATTRS.has(k)) { if (!COLOR.test(v.trim())) { errors.push(k + '="' + v + '" is not an allowed color. Use a hex like #c0392b, none, or var(--c1|--c2|--c3|--ink|--bg|--accent|--surface), or url(#gradientId)'); continue; } const u = v.match(/url\(#([^)]+)\)/); if (u) refs.push(u[1]); }
      if (URL_ATTRS.has(k)) { if (!/^url\(#[A-Za-z][\w-]{0,30}\)$/.test(v.trim())) { errors.push(k + " must be url(#id) pointing inside this SVG"); continue; } refs.push(v.match(/url\(#([^)]+)\)/)[1]); }
      if (k === "id") { if (!/^[A-Za-z][\w-]{0,30}$/.test(v)) { errors.push("invalid id '" + v + "'"); continue; } if (ids.has(v)) { errors.push("duplicate id '" + v + "'"); continue; } ids.add(v); }
      if (["opacity", "fill-opacity", "stroke-opacity", "stop-opacity", "flood-opacity"].includes(k) && !(parseFloat(v) >= 0 && parseFloat(v) <= 1)) { errors.push(k + " must be between 0 and 1"); continue; }
      if (k === "stdDeviation" && !(parseFloat(v) >= 0 && parseFloat(v) <= 6)) { errors.push("stdDeviation must be between 0 and 6"); continue; }
      if (["cx", "cy", "r", "rx", "ry", "x", "y", "x1", "y1", "x2", "y2", "width", "height", "stroke-width", "offset", "dx", "dy", "fx", "fy"].includes(k) && !/^-?[0-9.]+(e-?\d+)?%?$/.test(v.trim())) { errors.push(k + " must be a plain number"); continue; }
      attrs.push([k, v]);
    }
    if (errors.length) break;
    if (!selfClose) { stack.push(name); depthMax = Math.max(depthMax, stack.length); if (stack.length > MAX_DEPTH) { errors.push("nesting is too deep (limit " + MAX_DEPTH + ")"); break; } }
    out.push({ name, attrs, selfClose });
  }
  if (!errors.length && src.slice(last).trim()) errors.push("unexpected content at the end of the SVG");
  if (!errors.length && stack.length) errors.push("unclosed tag <" + stack[stack.length - 1] + ">");
  if (!errors.length && !shapes) errors.push("the SVG draws nothing (no path, circle, rect...)");
  if (!errors.length) refs.forEach(r => { if (!ids.has(r)) errors.push("reference to missing id '" + r + "'"); });
  if (errors.length) return { ok: false, errors };
  const prefix = (ns || "a") + "_";
  const idMap = k => prefix + k;
  const svg = out.map(t => {
    if (typeof t === "string") return t;
    const a = t.attrs.map(([k, v]) => {
      if (k === "id") v = idMap(v);
      else if (COLOR_ATTRS.has(k) || URL_ATTRS.has(k)) v = v.replace(/url\(#([^)]+)\)/g, (_, id) => "url(#" + idMap(id) + ")");
      return " " + k + '="' + v + '"';
    }).join("");
    return "<" + t.name + a + (t.selfClose ? "/>" : ">");
  }).join("");
  return { ok: true, svg, stats: { elements: count, shapes, bytes: svg.length, depth: depthMax } };
}

// Replace theme variables with concrete colors so the fragment can be rasterized outside the page.
function resolveVars(svg, p) {
  return svg.replace(/var\(--(c1|c2|c3|ink|bg|accent|surface)\)/g, (_, k) => p[k] || "#888888");
}
module.exports = { validateSvg, resolveVars, MAX_BYTES, ALLOWED_ELEMENTS: Object.keys(ELEMENTS) };
