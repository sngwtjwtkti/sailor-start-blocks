"use strict";
// Sailor game spec: schema (for Claude tool use), validation, deterministic repair, economy balancing.
const { ICON_IDS } = require("../library/shared/art.js");

const FONTS = {
  "Fredoka": "Fredoka:wght@500;600;700",
  "Baloo 2": "Baloo+2:wght@500;600;700;800",
  "Nunito": "Nunito:wght@600;700;800",
  "Rubik": "Rubik:wght@500;600;700;800",
  "Bricolage Grotesque": "Bricolage+Grotesque:opsz,wght@12..96,600;12..96,700;12..96,800",
  "Space Grotesk": "Space+Grotesk:wght@500;600;700",
  "Chakra Petch": "Chakra+Petch:wght@500;600;700",
  "Lexend": "Lexend:wght@500;600;700;800"
};
const FONT_IDS = Object.keys(FONTS);
const HEX = "^#[0-9a-fA-F]{6}$";
const color = { type: "string", pattern: HEX };
const icon = { type: "string", enum: ICON_IDS };
const id = { type: "string", pattern: "^[a-z][a-z0-9_]{1,23}$" };

const SCHEMA = {
  type: "object",
  required: ["fit", "title", "theme", "labels", "tap", "generators", "upgrades", "milestones", "prestige", "offline", "daily", "tutorial", "sound", "monetization"],
  properties: {
    fit: { type: "string", enum: ["direct", "adapted", "decline"], description: "direct: the idea is an idle/tycoon/clicker game. adapted: the idea is another genre and you turned it into an idle tycoon. decline: the request is harmful or not a game at all." },
    fit_note: { type: "string", maxLength: 220, description: "Required when fit is adapted or decline. One plain sentence to the user." },
    title: { type: "string", minLength: 2, maxLength: 26 },
    theme: {
      type: "object", required: ["setting", "palette", "font", "currency", "hero"],
      properties: {
        setting: { type: "string", maxLength: 80 },
        font: { type: "string", enum: FONT_IDS },
        hero: icon,
        currency: { type: "object", required: ["name", "icon"], properties: { name: { type: "string", minLength: 2, maxLength: 12 }, icon } },
        palette: {
          type: "object", required: ["bg", "surface", "ink", "accent", "art1", "art2", "art3", "scene"],
          properties: { bg: color, surface: color, ink: color, accent: color, art1: color, art2: color, art3: color, scene: color },
          description: "bg: page background. surface: bottom panel and chips. ink: main text, must contrast strongly with bg and surface. accent: buy buttons. art1/art2/art3: illustration main/secondary/highlight. scene: ground or water band behind the hero."
        }
      }
    },
    labels: { type: "object", required: ["generators", "upgrades"], properties: { generators: { type: "string", maxLength: 12 }, upgrades: { type: "string", maxLength: 12 }, store: { type: "string", maxLength: 12 } } },
    tap: { type: "object", required: ["label", "base"], properties: { label: { type: "string", maxLength: 28 }, base: { type: "number", minimum: 1, maximum: 10 }, rateShare: { type: "number", minimum: 0, maximum: 0.1 } } },
    generators: {
      type: "array", minItems: 4, maxItems: 8,
      items: { type: "object", required: ["id", "name", "icon", "baseCost", "baseRate", "costGrowth"],
        properties: { id, name: { type: "string", minLength: 2, maxLength: 18 }, icon, baseCost: { type: "number", exclusiveMinimum: 0 }, baseRate: { type: "number", exclusiveMinimum: 0 }, costGrowth: { type: "number", minimum: 1.07, maximum: 1.25 } } }
    },
    upgrades: {
      type: "array", minItems: 4, maxItems: 16,
      items: { type: "object", required: ["id", "name", "description", "target", "multiplier", "cost"],
        properties: { id, name: { type: "string", minLength: 2, maxLength: 22 }, description: { type: "string", maxLength: 44 }, target: { type: "string", description: "'tap', 'all', or a generator id" }, multiplier: { type: "number", minimum: 1.5, maximum: 10 }, cost: { type: "number", exclusiveMinimum: 0 }, icon,
          requires: { type: "object", required: ["generator", "count"], properties: { generator: { type: "string" }, count: { type: "integer", minimum: 1, maximum: 200 } } } } }
    },
    milestones: { type: "array", maxItems: 8, items: { type: "object", required: ["coins", "message"], properties: { coins: { type: "number", exclusiveMinimum: 0 }, message: { type: "string", maxLength: 40 } } } },
    prestige: { type: "object", required: ["enabled"], properties: { enabled: { type: "boolean" }, name: { type: "string", maxLength: 18 }, currencyName: { type: "string", maxLength: 12 }, threshold: { type: "number" }, bonusPerPoint: { type: "number", minimum: 0.01, maximum: 0.1 } } },
    offline: { type: "object", required: ["enabled"], properties: { enabled: { type: "boolean" }, maxHours: { type: "number", minimum: 1, maximum: 24 }, efficiency: { type: "number", minimum: 0.1, maximum: 1 } } },
    daily: { type: "object", required: ["enabled"], properties: { enabled: { type: "boolean" }, reward: { type: "number", minimum: 1 } } },
    tutorial: { type: "array", minItems: 2, maxItems: 4, items: { type: "string", maxLength: 64 } },
    sound: { type: "object", required: ["enabled", "style"], properties: { enabled: { type: "boolean" }, style: { type: "string", enum: ["soft", "retro"] } } },
    customArt: { type: "array", maxItems: 4, description: "Optional bespoke artwork Sailor will draw for the most important visuals. icon is the kit icon id it replaces (and falls back to if drawing fails).",
      items: { type: "object", required: ["icon", "kind", "brief"], properties: { icon, kind: { type: "string", enum: ["2d", "3d"] }, brief: { type: "string", minLength: 12, maxLength: 260 } } } },
    monetization: { type: "object", properties: {
      rewardedAd: { type: "object", properties: { enabled: { type: "boolean" } } },
      iap: { type: "array", maxItems: 4, items: { type: "object", required: ["id", "name", "description", "price", "grants"], properties: { id, name: { type: "string", maxLength: 20 }, description: { type: "string", maxLength: 40 }, price: { type: "string", maxLength: 8 }, icon, grants: { type: "object", properties: { coins: { type: "number" }, boostMinutes: { type: "number" } } } } } }
    } }
  }
};

/* ---------- tiny JSON-schema validator (subset we use) ---------- */
function check(schema, v, path, errs) {
  if (schema.type === "object") {
    if (!v || typeof v !== "object" || Array.isArray(v)) { errs.push(path + " must be an object"); return; }
    (schema.required || []).forEach(k => { if (v[k] === undefined) errs.push(path + "." + k + " is missing"); });
    Object.keys(schema.properties || {}).forEach(k => { if (v[k] !== undefined) check(schema.properties[k], v[k], path + "." + k, errs); });
  } else if (schema.type === "array") {
    if (!Array.isArray(v)) { errs.push(path + " must be a list"); return; }
    if (schema.minItems != null && v.length < schema.minItems) errs.push(path + " needs at least " + schema.minItems + " items");
    if (schema.maxItems != null && v.length > schema.maxItems) errs.push(path + " allows at most " + schema.maxItems + " items");
    v.forEach((x, i) => check(schema.items, x, path + "[" + i + "]", errs));
  } else if (schema.type === "string") {
    if (typeof v !== "string") { errs.push(path + " must be text"); return; }
    if (schema.minLength != null && v.trim().length < schema.minLength) errs.push(path + " is too short");
    if (schema.maxLength != null && v.length > schema.maxLength) errs.push(path + " is longer than " + schema.maxLength + " characters (" + v.length + ")");
    if (schema.enum && !schema.enum.includes(v)) errs.push(path + " must be one of: " + schema.enum.join(", "));
    if (schema.pattern && !new RegExp(schema.pattern).test(v)) errs.push(path + " has an invalid format");
  } else if (schema.type === "number" || schema.type === "integer") {
    if (typeof v !== "number" || !isFinite(v)) { errs.push(path + " must be a number"); return; }
    if (schema.type === "integer" && !Number.isInteger(v)) errs.push(path + " must be a whole number");
    if (schema.minimum != null && v < schema.minimum) errs.push(path + " must be at least " + schema.minimum);
    if (schema.maximum != null && v > schema.maximum) errs.push(path + " must be at most " + schema.maximum);
    if (schema.exclusiveMinimum != null && v <= schema.exclusiveMinimum) errs.push(path + " must be greater than " + schema.exclusiveMinimum);
  } else if (schema.type === "boolean") {
    if (typeof v !== "boolean") errs.push(path + " must be true or false");
  }
}

/* ---------- color math ---------- */
function rgb(h) { const n = parseInt(h.slice(1), 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255]; }
function hex(c) { return "#" + c.map(x => Math.max(0, Math.min(255, Math.round(x))).toString(16).padStart(2, "0")).join(""); }
function lum(h) { return rgb(h).map(c => { c /= 255; return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); }).reduce((a, c, i) => a + c * [0.2126, 0.7152, 0.0722][i], 0); }
function contrast(a, b) { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); }
function mix(a, b, t) { const x = rgb(a), y = rgb(b); return hex(x.map((c, i) => c + (y[i] - c) * t)); }
function bestText(bg) { return contrast("#ffffff", bg) >= contrast("#111418", bg) ? "#ffffff" : "#111418"; }

/* Fix palette problems deterministically; returns list of fixes made. */
function fixPalette(p) {
  const fixes = [];
  const needInk = Math.min(contrast(p.ink, p.bg), contrast(p.ink, p.surface));
  if (needInk < 7) {
    const dark = lum(p.bg) > 0.35;
    let ink = p.ink;
    for (let t = 0.15; t <= 1.0001 && Math.min(contrast(ink, p.bg), contrast(ink, p.surface)) < 7; t += 0.15) ink = mix(p.ink, dark ? "#0b0d10" : "#ffffff", t);
    if (Math.min(contrast(ink, p.bg), contrast(ink, p.surface)) < 4.5) ink = bestText(p.bg);
    if (ink !== p.ink) { fixes.push("ink " + p.ink + " → " + ink); p.ink = ink; }
  }
  // accent must stand out from surface (buttons) and hold readable text
  if (contrast(p.accent, p.surface) < 1.8) {
    const dark = lum(p.surface) > 0.35; const a = mix(p.accent, dark ? "#000000" : "#ffffff", 0.35);
    fixes.push("accent " + p.accent + " → " + a); p.accent = a;
  }
  // illustrations must be visible against the stage
  ["art1", "art2"].forEach(k => {
    if (contrast(p[k], p.bg) < 1.35 && contrast(p[k], p.scene) < 1.35) {
      const dark = lum(p.bg) > 0.35; const c = mix(p[k], dark ? "#000000" : "#ffffff", 0.3);
      fixes.push(k + " " + p[k] + " → " + c); p[k] = c;
    }
  });
  return fixes;
}
function derivedColors(p) {
  const accentInk = bestText(p.accent);
  let muted = mix(p.ink, p.surface, 0.36);
  if (Math.min(contrast(muted, p.surface), contrast(muted, p.bg)) < 4.5) muted = mix(p.ink, p.surface, 0.2);
  if (Math.min(contrast(muted, p.surface), contrast(muted, p.bg)) < 4.5) muted = p.ink;
  const line = mix(p.ink, p.surface, 0.82);
  return { accentInk, muted, line };
}

/* ---------- economy simulation ---------- */
// Greedy active player: taps 4×/s for the first 10 minutes, then 1×/s; buys the best value item each second.
function simulate(spec, maxSec = 3600 * 2) {
  const gens = spec.generators, ups = spec.upgrades;
  const owned = {}; gens.forEach(g => owned[g.id] = 0);
  const bought = {}; let coins = 0, total = 0;
  const firstBuy = {}; let firstPurchase = null, prestigeAt = null;
  const upMult = t => ups.reduce((m, u) => bought[u.id] && (u.target === t || (u.target === "all" && t !== "tap")) ? m * u.multiplier : m, 1);
  const rate = () => gens.reduce((s, g) => s + g.baseRate * owned[g.id] * upMult(g.id), 0);
  const cost = g => g.baseCost * Math.pow(g.costGrowth, owned[g.id]);
  for (let t = 1; t <= maxSec; t++) {
    const r = rate();
    const taps = t <= 600 ? 4 : 1;
    const income = r + taps * (spec.tap.base * upMult("tap") + r * (spec.tap.rateShare || 0));
    coins += income; total += income;
    if (!isFinite(coins)) return { error: "economy overflow at " + t + "s" };
    if (spec.prestige.enabled && prestigeAt == null && total >= spec.prestige.threshold) prestigeAt = t;
    for (let k = 0; k < 50; k++) {
      let best = null, bestScore = Infinity;
      gens.forEach((g, i) => {
        if (i > 0 && owned[gens[i - 1].id] === 0) return;
        const c = cost(g), gain = g.baseRate * upMult(g.id);
        const score = c / gain + c / Math.max(income, 1e-9);
        if (score < bestScore) { bestScore = score; best = { kind: "g", g, c }; }
      });
      ups.forEach(u => {
        if (bought[u.id]) return;
        if (u.requires && owned[u.requires.generator] < u.requires.count) return;
        if (u.target !== "tap" && u.target !== "all" && !owned[u.target]) return;
        const cur = u.target === "tap" ? taps * spec.tap.base * upMult("tap") : u.target === "all" ? r : gens.filter(g => g.id === u.target).reduce((s, g) => s + g.baseRate * owned[g.id] * upMult(g.id), 0);
        const gain = cur * (u.multiplier - 1);
        if (gain <= 0) return;
        const score = u.cost / gain + u.cost / Math.max(income, 1e-9);
        if (score < bestScore) { bestScore = score; best = { kind: "u", u, c: u.cost }; }
      });
      if (!best || best.c > coins) break;
      coins -= best.c;
      if (firstPurchase == null) firstPurchase = t;
      if (best.kind === "g") { owned[best.g.id]++; if (firstBuy[best.g.id] == null) firstBuy[best.g.id] = t; }
      else bought[best.u.id] = true;
    }
  }
  return { firstPurchase, firstBuy, prestigeAt, finalRate: rate(), total };
}

// Targets a fun curve: first buy fast, every generator discovered, last one within ~45 minutes of active play.
function judgeBalance(spec, sim) {
  const problems = [];
  if (sim.error) return [sim.error];
  if (sim.firstPurchase == null || sim.firstPurchase > 15) problems.push("first purchase takes " + (sim.firstPurchase || "forever") + "s (target ≤ 15s)");
  const g = spec.generators;
  const times = g.map(x => sim.firstBuy[x.id]);
  times.forEach((t, i) => { if (t == null) problems.push(g[i].name + " is never bought in 2 hours of play"); });
  const last = times[times.length - 1];
  if (last != null && last > 45 * 60) problems.push("last generator unlocks at " + Math.round(last / 60) + " min (target ≤ 45 min)");
  if (times[1] != null && times[1] > 90) problems.push("second generator takes " + times[1] + "s (target ≤ 90s)");
  if (last != null && last < 8 * 60) problems.push("everything is unlocked in " + Math.round(last / 60) + " min (target ≥ 8 min), the game would feel short");
  if (spec.prestige.enabled && (sim.prestigeAt == null || sim.prestigeAt > 75 * 60 || sim.prestigeAt < 12 * 60)) problems.push("prestige unlocks at " + (sim.prestigeAt ? Math.round(sim.prestigeAt / 60) + " min" : "never") + " (target 12–75 min)");
  return problems;
}

// Proven fallback curve: keeps Claude's names/art/theme, replaces numbers.
function applyCurve(spec) {
  const n = spec.generators.length;
  const costs = [15, 110, 1200, 13000, 140000, 1.6e6, 2e7, 3e8];
  const pay = [12, 22, 40, 70, 120, 200, 330, 540];
  spec.tap.base = 1; spec.tap.rateShare = spec.tap.rateShare == null ? 0.02 : Math.min(spec.tap.rateShare, 0.05);
  spec.generators.forEach((g, i) => { g.baseCost = costs[i]; g.baseRate = +(costs[i] / pay[i]).toPrecision(3); g.costGrowth = 1.15; });
  const genIds = spec.generators.map(g => g.id);
  let perTarget = {};
  spec.upgrades.forEach((u, k) => {
    const idx = genIds.indexOf(u.target);
    const tier = (perTarget[u.target] = (perTarget[u.target] || 0) + 1);
    if (u.target === "tap") { u.cost = 100 * Math.pow(25, tier - 1); u.multiplier = 2; delete u.requires; }
    else if (u.target === "all") { u.cost = costs[Math.min(n - 1, 2 + tier)] * 12; u.multiplier = 2; delete u.requires; }
    else if (idx >= 0) { u.cost = costs[idx] * 10 * Math.pow(6, tier - 1); u.multiplier = u.multiplier >= 2 ? Math.min(u.multiplier, 3) : 2; u.requires = { generator: u.target, count: tier === 1 ? 5 : 10 * (tier - 1) + 5 }; }
  });
  return spec;
}
function tunePrestige(spec) {
  if (!spec.prestige.enabled) return;
  // Threshold = total earned at ~25 minutes of the greedy simulation (prestige off during probe).
  const probe = JSON.parse(JSON.stringify(spec)); probe.prestige.enabled = false;
  const s = simulate(probe, 25 * 60);
  spec.prestige.threshold = Number((s.total || 1e6).toPrecision(2));
}
function tuneMilestones(spec) {
  const probe = JSON.parse(JSON.stringify(spec)); probe.prestige.enabled = false;
  const marks = [60, 240, 600, 1200, 2400];
  const msgs = spec.milestones && spec.milestones.length ? spec.milestones : [];
  const out = [];
  marks.forEach((sec, i) => { const s = simulate(probe, sec); if (msgs[i]) out.push({ coins: Number(s.total.toPrecision(2)), message: msgs[i].message }); });
  spec.milestones = out;
}

/* ---------- normalize + validate + balance (the deterministic gate) ---------- */
function prepare(rawSpec, gameId) {
  const spec = JSON.parse(JSON.stringify(rawSpec));
  spec.id = gameId; spec.genre = "idle";
  const errs = [];
  check(SCHEMA, spec, "spec", errs);
  if (errs.length) return { ok: false, errors: errs };
  // references
  const ids = new Set(), genIds = new Set(spec.generators.map(g => g.id));
  spec.generators.concat(spec.upgrades).forEach(x => { if (ids.has(x.id)) errs.push("duplicate id " + x.id); ids.add(x.id); });
  spec.upgrades.forEach(u => {
    if (u.target !== "tap" && u.target !== "all" && !genIds.has(u.target)) errs.push("upgrade " + u.id + " targets unknown generator " + u.target);
    if (u.requires && !genIds.has(u.requires.generator)) errs.push("upgrade " + u.id + " requires unknown generator " + u.requires.generator);
  });
  if (!spec.upgrades.some(u => u.target === "tap")) errs.push("needs at least one tap upgrade");
  if (spec.prestige.enabled && (!spec.prestige.name || !spec.prestige.currencyName)) errs.push("prestige needs a name and currencyName");
  if ((spec.fit === "adapted" || spec.fit === "decline") && !spec.fit_note) errs.push("fit_note is required when fit is " + spec.fit);
  if (errs.length) return { ok: false, errors: errs };
  // defaults
  spec.prestige.bonusPerPoint = spec.prestige.bonusPerPoint || 0.02;
  spec.prestige.threshold = spec.prestige.threshold || 1e6;
  spec.offline.maxHours = spec.offline.maxHours || 8; spec.offline.efficiency = spec.offline.efficiency || 0.5;
  spec.daily.reward = spec.daily.reward || 100;
  spec.monetization = spec.monetization || {}; spec.monetization.iap = spec.monetization.iap || [];
  spec.labels.store = spec.labels.store || "Store";
  // palette
  const fixes = fixPalette(spec.theme.palette);
  // balance
  let sim = simulate(spec), problems = judgeBalance(spec, sim), rebalanced = false;
  if (problems.length) { applyCurve(spec); rebalanced = true; }
  tunePrestige(spec); tuneMilestones(spec);
  sim = simulate(spec); problems = judgeBalance(spec, sim);
  if (problems.length) return { ok: false, errors: problems.map(p => "balance: " + p) };
  return { ok: true, spec, notes: { paletteFixes: fixes, rebalanced, sim: { firstPurchase: sim.firstPurchase, lastGeneratorMin: Math.round(sim.firstBuy[spec.generators[spec.generators.length - 1].id] / 60), prestigeMin: sim.prestigeAt ? Math.round(sim.prestigeAt / 60) : null } } };
}

module.exports = { SCHEMA, FONTS, FONT_IDS, prepare, simulate, judgeBalance, applyCurve, contrast, derivedColors, fixPalette, check, mix, hex, rgb, lum, bestText, ICON_IDS, schemaParts: { color, icon, id } };
