"use strict";
const assert=require('node:assert/strict');
const jpeg=require('jpeg-js');
const {referenceBody,loadReferenceImages,sameReferences}=require('../src/reference-images');
const claude=require('../src/claude');
(async()=>{
 const id='aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa',owner='bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb';
 const bytes=jpeg.encode({width:1,height:1,data:Buffer.from([12,23,34,255])}).data;
 const db={q:encodeURIComponent,list:async()=>[{id,owner_id:owner,path:owner+'/'+id+'.jpg',mime:'image/jpeg',bytes:bytes.length,name:'Reference'}]};
 const before=global.fetch;let reads=0;
 global.fetch=async()=>{reads++;return new Response(bytes)};
 let blocks;
 try{blocks=await loadReferenceImages(db,{image_ids:[id],owner_id:owner},{SUPABASE_URL:'https://storage.test',SUPABASE_SERVICE_ROLE_KEY:'test-only'});assert.equal(reads,1);assert.equal(blocks[1].source.media_type,'image/jpeg');
  await assert.rejects(loadReferenceImages({...db,list:async()=>[]},{image_ids:[id],owner_id:owner}),/not in this account/);assert.equal(reads,1,'foreign images never downloaded');
  await assert.rejects(loadReferenceImages(db,{image_ids:Array(5).fill(null).map((_,i)=>id.slice(0,-1)+i),owner_id:owner}),/Invalid reference/);
 }finally{global.fetch=before;}
 const original={messages:[{role:'user',content:[{type:'text',text:'make it like this'}]}]};const body=referenceBody(original,blocks);
 assert.equal(original.messages[0].content.length,1,'checkpoint messages are never mutated with large base64');assert.equal(body.messages[0].content.filter(x=>x.type==='image').length,1);
 assert.equal(sameReferences([id],[]),false);assert.equal(sameReferences([id],[id]),true);
 const big={messages:[{role:'user',content:[{type:'image',source:{type:'base64',data:'A'.repeat(1000000)}}]}]};
 assert.ok(claude.estimateInput(big)>=20000&&claude.estimateInput(big)<21000,'image hold covers vision tokens, not base64 text tokens');
 assert.ok(claude.estimateInput({messages:[{role:'user',content:[{type:'image',source:{type:'base64',data:'small'}}]}]})>=20000,'Small images are still reserved as vision input');
 assert.ok(claude.estimateInput({messages:[{role:'user',content:[{type:'tool_result',data:'A'.repeat(1000000)}]}]})>330000,'Ordinary tool data must never be discounted as images');
 const keyBefore=process.env.ANTHROPIC_API_KEY;process.env.ANTHROPIC_API_KEY='test-only';let estimate=0,providerCalls=0,settled=0;
 global.fetch=async(_,opts)=>{providerCalls++;const b=JSON.parse(opts.body);assert.equal(b.messages[0].content.filter(x=>x.type==='image').length,1);const name=b.tool_choice.name;return new Response([{type:'message_start',message:{usage:{input_tokens:120}}},{type:'content_block_start',index:0,content_block:{type:'tool_use',id:'call',name}},{type:'content_block_delta',index:0,delta:{type:'input_json_delta',partial_json:'{}'}},{type:'content_block_stop',index:0},{type:'message_delta',delta:{stop_reason:'tool_use'},usage:{output_tokens:20}}].map(e=>'data: '+JSON.stringify(e)+'\n\n').join(''));};
 try{await claude.withMeter({referenceImages:blocks,begin:async(_,e)=>{estimate=e;return {ok:true,hold:'h'}},end:async()=>{settled++}},()=>claude.converse({system:'test',messages:original.messages,tool:{name:'edit_game',input_schema:{type:'object'}}}));assert.equal(providerCalls,1,'image analysis adds no separate paid call');assert.equal(settled,1);assert.ok(estimate>=20000);}
 finally{global.fetch=before;if(keyBefore===undefined)delete process.env.ANTHROPIC_API_KEY;else process.env.ANTHROPIC_API_KEY=keyBefore;}
 console.log('Reference images: owner isolation, image bounds, immutable checkpoint, conservative hold and one-call metering passed');
})().catch(e=>{console.error(e);process.exitCode=1});