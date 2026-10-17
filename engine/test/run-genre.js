// usage: node test/run-genre.js <genre> [spec.json]
const fs=require('fs');const {chromium}=require(process.env.PW_PATH||'playwright');
const {assemble}=require('../src/assemble.js');
(async()=>{
 const genre=process.argv[2];const mod=require('../src/genres/'+genre+'.js');
 const raw=JSON.parse(fs.readFileSync(process.argv[3]||__dirname+'/specs/'+genre+'.json','utf8'));
 let t=Date.now();const p=mod.prepare(raw,'test-'+genre);
 if(!p.ok){console.log('PREPARE FAIL',p.errors);process.exit(1)}
 console.log('prepare ok in',Date.now()-t,'ms; notes',JSON.stringify(p.notes));
 const {html}=assemble(p.spec,{qa:true});fs.writeFileSync('/tmp/game-'+genre+'.html',html);console.log('html',html.length,'bytes');
 const b=await chromium.launch();t=Date.now();
 const r=await mod.qa(b,html,p.spec);await b.close();
 console.log('QA',r.passed?'PASSED':'FAILED','in',Date.now()-t,'ms |',r.checks.filter(c=>c.ok).length+'/'+r.checks.length,'checks');
 if(r.failures.length)console.log('failures',r.failures);if(r.warnings.length)console.log('warnings',r.warnings);
 r.screenshots.forEach(s=>fs.writeFileSync('/tmp/qa-'+genre+'-'+s.name+'.png',Buffer.from(s.png,'base64')));
 process.exit(r.passed?0:1);
})().catch(e=>{console.error(e);process.exit(1)});
