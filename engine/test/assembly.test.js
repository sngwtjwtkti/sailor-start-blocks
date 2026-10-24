"use strict";
// Claude assembles games from Sailor's engine parts; rebuilding a part or writing a system twice is rejected,
// while code an older game already had is never re-blamed.
const assert = require("assert");
const fs = require("fs");
const { assemblyLint } = require("../src/open/assembly.js");
const ex = d => fs.readFileSync(__dirname + "/../library/examples/" + d + "/game.js", "utf8");
["sunny-ranch", "horse-dash", "pocket-breaker"].forEach(d => assert.deepStrictEqual(assemblyLint(ex(d), ""), [], d + " passes"));
const raw = "const r = new THREE.WebGLRenderer();\nrequestAnimationFrame(tick);\nconst p = new THREE.Points(g, m);";
const e = assemblyLint(raw, "");
assert.ok(e.some(x => /Studio\.World/.test(x)), "own renderer rejected");
assert.ok(e.some(x => /W\.loop/.test(x)), "own frame loop rejected");
assert.ok(e.some(x => /W\.vfx/.test(x)), "own particles rejected");
assert.deepStrictEqual(assemblyLint(raw + "\nlet ok = 1;", raw), [], "lines the old game already had are allowed");
const dup = "// @file a.js\nfunction spawnEnemy() {}\n// @file b.js\nfunction spawnEnemy() {}";
assert.ok(assemblyLint(dup, "").some(x => /already defined in a\.js/.test(x)), "duplicate system rejected");
assert.deepStrictEqual(assemblyLint(dup, dup), [], "old duplicates are not re-blamed");
const open = require("../src/genres/open.js");
assert.strictEqual(typeof open.prepare, "function");
console.log("assembly guard ok");
