const assert=require('assert');const {dropEmptyImages}=require('../src/claude.js');
const good="A".repeat(200);
const out=dropEmptyImages({messages:[{role:"user",content:[{type:"tool_result",tool_use_id:"x",content:[{type:"text",text:"report"},{type:"text",text:"Screenshot: a"},{type:"image",source:{type:"base64",media_type:"image/png",data:""}},{type:"text",text:"Screenshot: b"},{type:"image",source:{type:"base64",media_type:"image/png",data:good}}]}]}]});
const c=out.messages[0].content[0].content;
assert.strictEqual(c.filter(b=>b.type==="image").length,1);assert.ok(!c.some(b=>b.text==="Screenshot: a"));
const only=dropEmptyImages({messages:[{role:"user",content:[{type:"tool_result",tool_use_id:"y",content:[{type:"image",source:{type:"base64",data:""}}]}]}]});
assert.ok(only.messages[0].content[0].content.length===1);
console.log("empty-images ok");
