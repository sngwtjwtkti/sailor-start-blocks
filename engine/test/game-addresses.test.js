"use strict";
// Live regression uses disposable games only, never builds or provider calls.
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const { createDb } = require('../src/db');
async function main() {
  const db=createDb();
  const owner=await db.one('games','select=owner_id');
  assert.ok(owner,'Needs an existing creator');
  const ids=[];
  try {
    const a=await db.insert('games',{owner_id:owner.owner_id,title:'Address regression A',prompt:'Address regression only'});ids.push(a.id);
    const b=await db.insert('games',{owner_id:owner.owner_id,title:'Address regression B',prompt:'Address regression only'});ids.push(b.id);
    assert.match(a.slug,/^[a-f0-9]{6}$/,'Automatic names are short');
    assert.notEqual(a.slug,b.slug,'Each game receives a different name');
    const target='test-'+crypto.randomBytes(8).toString('hex');
    const results=await Promise.allSettled(ids.map(id=>db.update('games','id=eq.'+id,{slug:target})));
    assert.equal(results.filter(r=>r.status==='fulfilled').length,1,'Exactly one concurrent claim succeeds');
    assert.equal(results.filter(r=>r.status==='rejected').length,1,'The duplicate claim is rejected');
    const winner=await db.one('games','slug=eq.'+target);
    assert.ok(winner);
    await db.update('games','id=eq.'+winner.id,{slug:target+'-new'});
    assert.equal(await db.one('game_addresses','slug=eq.'+target),null,'Renaming immediately releases the old name');
    const loser=ids.find(id=>id!==winner.id);
    assert.ok(loser);
    await db.update('games','id=eq.'+loser,{slug:target});
    assert.equal((await db.one('games','id=eq.'+loser)).slug,target,'Released names are reusable immediately');
    console.log('Live address regression passed: six-character generation, concurrent uniqueness, immediate release and reuse');
  } finally {
    for(const id of ids)await db.rest('games?id=eq.'+id,{method:'DELETE'});
  }
}
main().catch(e=>{console.error(e.message);process.exitCode=1});