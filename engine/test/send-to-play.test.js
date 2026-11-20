"use strict";
const test = require("node:test"), assert = require("node:assert");
const { sendToPlay } = require("../src/android.js");
const quiet = { info() {}, warn() {} };
function mem(files) { const put = {}; return { put, get: async (b, p) => files[p] || null, put: async (b, p, v) => { put[p] = JSON.parse(v.toString()); }, saved: put }; }
const app = { game_id: "g1", package_name: "games.sailor.x", version_name: "1.0" };

test("no saved key: nothing is uploaded", async () => {
  let called = false; const s = mem({});
  assert.equal(await sendToPlay(app, s, Buffer.from("a"), quiet, async () => { called = true; }), null);
  assert.equal(called, false);
});
test("saved key: uploads to internal track and records success", async () => {
  const s = mem({ "g1/play-key.json": Buffer.from("{}") }); let args;
  const r = await sendToPlay(app, s, Buffer.from("a"), quiet, async (a) => { args = a; return { versionCode: 7, track: "internal" }; });
  assert.equal(args.track, "internal"); assert.equal(args.packageName, "games.sailor.x");
  assert.equal(r.ok, true); assert.equal(s.saved["g1/play-status.json"].version_code, 7);
});
test("upload failure is recorded, not thrown", async () => {
  const s = mem({ "g1/play-key.json": Buffer.from("{}") });
  const r = await sendToPlay(app, s, Buffer.from("a"), quiet, async () => { throw new Error("Google Play refused the key"); });
  assert.equal(r.ok, false); assert.match(s.saved["g1/play-status.json"].error, /refused/);
});
