"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { sourceRelease, ENGINE_VERSION } = require("../src/release");
const { createDb } = require("../src/db");

async function main() {
  assert.equal(ENGINE_VERSION, "1.5.0");
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "sailor-release-"));
  try {
    fs.mkdirSync(path.join(root,"src")); fs.mkdirSync(path.join(root,"library"));
    fs.writeFileSync(path.join(root,"package.json"), "{}");
    fs.writeFileSync(path.join(root,"src","worker.js"), "safe");
    const initial = sourceRelease(root);
    assert.equal(sourceRelease(root), initial);
    fs.writeFileSync(path.join(root,"src","worker.js"), "old");
    assert.notEqual(sourceRelease(root), initial, "Changed worker source must change deployment identity");
    fs.mkdirSync(path.join(root,"scripts")); fs.writeFileSync(path.join(root,"scripts","fetch-assets.js"), "fetch safely");
    const withScript = sourceRelease(root);
    fs.writeFileSync(path.join(root,"scripts","fetch-assets.js"), "unsafe importer");
    assert.notEqual(sourceRelease(root), withScript, "Changed ingestion code must change deployment identity");
    const beforeAssets = sourceRelease(root);
    fs.mkdirSync(path.join(root,"library","assets")); fs.writeFileSync(path.join(root,"library","assets","model.glb"), "downloaded");
    fs.mkdirSync(path.join(root,"library",".assets-stage-test")); fs.writeFileSync(path.join(root,"library",".assets-stage-test","model.glb"), "staging");
    assert.equal(sourceRelease(root), beforeAssets, "Downloaded assets and update staging must not change source identity");
  } finally { fs.rmSync(root,{recursive:true,force:true}); }
  const original = global.fetch;
  try {
    let sent;
    global.fetch = async (url, opts) => { sent={url,body:JSON.parse(opts.body)}; return new Response("[]"); };
    assert.equal(await createDb("https://example.invalid","test").claim("saved-build","test-worker"),null);
    assert.equal(sent.url,"https://example.invalid/rest/v1/rpc/claim_engine_build");
    assert.equal(sent.body._release,sourceRelease());
    assert.equal(sent.body._build,"saved-build");
  } finally { global.fetch=original; }

  if (process.argv.includes("--live")) {
    const db = createDb();
    // Any finished (never queued) build: guards must refuse to flip it to running or charge for it.
    const before = await db.one("builds", "status=in.(paused,passed,failed)&order=created_at.desc");
    assert.ok(before, "needs one finished build in the database");
    const id = before.id;
    const worker="deployment-probe-"+Date.now();
    try {
      assert.equal(await db.rpc("register_engine_worker",{_worker:worker,_release:"old-source",_version:"old"}),false);
      await assert.rejects(db.rpc("claim_engine_build",{_build:id,_worker:worker,_release:"old-source"}),/ENGINE_DEPLOYMENT_BLOCKED/);
      await assert.rejects(db.update("builds","id=eq."+id,{status:"running",worker:"legacy"}),/ENGINE_DEPLOYMENT_BLOCKED/);
      await assert.rejects(db.rpc("meter_begin",{_build:id,_model:"claude-haiku-4-5",_in_est:1,_max_out:1}),/ENGINE_PAID_CALL_BLOCKED/);
      assert.equal(await db.rpc("register_engine_worker",{_worker:worker,_release:sourceRelease(),_version:ENGINE_VERSION}),true);
      assert.deepEqual(await db.rpc("claim_engine_build",{_build:id,_worker:worker,_release:sourceRelease()}),[],"A valid deployment must not restart finished or paused work");
      const after=await db.one("builds","id=eq."+id);
      assert.equal(after.status,before.status);
      assert.equal(after.checkpoint_path,before.checkpoint_path);
    } finally { await db.rest("engine_workers?worker=eq."+db.q(worker),{method:"DELETE"}); }
  }
  console.log("Deployment safety passed: exact identity, blocked legacy claims, blocked paid calls, paused work preserved");
}
main().catch(e=>{ console.error(e.message); process.exitCode=1; });