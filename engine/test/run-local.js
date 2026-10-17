const fs=require('fs');const {chromium}=require(process.env.PW_PATH||'playwright');
const {prepare}=require('../src/spec.js');const {assemble}=require('../src/assemble.js');const {runQA}=require('../src/qa.js');
(async()=>{
 const raw=JSON.parse(fs.readFileSync(process.argv[2]||__dirname+'/sample-spec.json','utf8'));
 const p=prepare(raw,'test-game-1');
 if(!p.ok){console.log('PREPARE FAIL',p.errors);process.exit(1)}
 console.log('notes',JSON.stringify(p.notes));
 let {html}=assemble(p.spec,{qa:true});fs.writeFileSync("/tmp/game.html",html);
 const b=await chromium.launch();const t=Date.now();
 const r=await runQA(b,html,p.spec);await b.close();
 console.log('QA',r.passed?'PASSED':'FAILED','in',Date.now()-t,'ms');console.log('failures',r.failures);console.log('warnings',r.warnings);
 console.log('checks',r.checks.length,'ok',r.checks.filter(c=>c.ok).length);
 r.screenshots.forEach(s=>fs.writeFileSync('/tmp/qa-'+s.name+'.png',Buffer.from(s.png,'base64')));
})().catch(e=>{console.error(e);process.exit(1)});
