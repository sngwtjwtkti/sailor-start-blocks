import { test } from 'node:test';
import assert from 'node:assert/strict';
import worker from './game-domains.mjs';
test('wildcard maps to public game, not creator credentials',async()=>{
  const previous=globalThis.fetch;let seen;
  globalThis.fetch=async(url,options)=>{seen={url:String(url),options};return new Response('game')};
  try{
    const r=await worker.fetch(new Request('https://abc123.sailor.games/?level=2',{headers:{cookie:'test-session',authorization:'Bearer test'}}),{});
    assert.equal(seen.url,'https://sailor.build/g/abc123?level=2');
    assert.equal(seen.options.headers.get('cookie'),null);assert.equal(seen.options.headers.get('authorization'),null);
    assert.equal(await r.text(),'game');assert.equal(r.headers.get('cache-control'),'no-store');
    await worker.fetch(new Request('https://play.example.com/'),{});
    assert.equal(seen.url,'https://sailor.build/d/play.example.com');
    assert.equal((await worker.fetch(new Request('https://play.example.com/.well-known/assetlinks.json'),{})).status,404);
    assert.equal((await worker.fetch(new Request('https://www.sailor.games/'),{})).status,301);
    assert.equal((await worker.fetch(new Request('https://abc123.sailor.games/api/sailor-admin'),{})).status,404);
    assert.equal((await worker.fetch(new Request('https://abc123.sailor.games/',{method:'POST'}),{})).status,405);
    const sw=await worker.fetch(new Request('https://abc123.sailor.games/sw.js'),{});
    assert.equal(sw.status,200);assert.equal(seen.url,'https://sailor.build/sw.js');
    const al=await worker.fetch(new Request('https://abc123.sailor.games/.well-known/assetlinks.json'),{});
    assert.equal(al.status,200);assert.equal(seen.url,'https://sailor.build/api/public/assetlinks/abc123');
    globalThis.fetch=async()=>new Response(null,{status:302,headers:{location:'https://other.example'}});
    assert.equal((await worker.fetch(new Request('https://abc123.sailor.games/'),{})).status,502);
  }finally{globalThis.fetch=previous}
});