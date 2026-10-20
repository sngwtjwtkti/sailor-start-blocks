"use strict";
const assert = require("node:assert/strict");
const { thumbnailBytes, saveThumbnail } = require("../src/thumbnail");
const png = Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),Buffer.alloc(40)]);
const first = Buffer.concat([png,Buffer.from("first")]);
const qa = { passed:true, screenshots:[{name:"first-launch",png:first.toString("base64")},{name:"mid-game",png:png.toString("base64")}] };
(async () => {
  assert.deepEqual(thumbnailBytes(qa),png,"Reuse actual gameplay pixels, not an invented illustration");
  assert.equal(thumbnailBytes({...qa,passed:false}),null,"Never show failed playtest images as shipped previews");
  assert.equal(thumbnailBytes({passed:true,screenshots:[{png:Buffer.from("not png").toString("base64")}]}),null);
  let calls=0;
  assert.equal(await saveThumbnail({upload:async(bucket,path,bytes,type)=>{calls++;assert.equal(bucket,"game-builds");assert.deepEqual(bytes,png);assert.equal(type,"image/png");}},qa,"owner/game/v2/index.html"),"owner/game/v2/thumbnail.png");
  assert.equal(calls,1,"One upload only; no extra browser or model calls");
  assert.equal(await saveThumbnail({upload:async()=>{throw new Error("offline");}},qa,"owner/game/v2/index.html",{warn:()=>{}}),null,"A screenshot failure must not fail a playable game");
  console.log("Actual screenshot reuse passed: no additional generation calls");
})().catch(e=>{console.error(e);process.exitCode=1;});