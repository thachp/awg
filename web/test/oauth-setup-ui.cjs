// Exercise the real built onboarding UI with fabricated HTTP responses.
// No accounts, records, external providers or production services are touched.
const {chromium}=require(process.env.AWG_PLAYWRIGHT_MODULE||'playwright');
const fs=require('fs'),path=require('path'),assert=require('assert/strict');
const root=path.resolve(__dirname,'../dist');
(async()=>{
 const browser=await chromium.launch({headless:true});
 try{
  const page=await browser.newPage({viewport:{width:430,height:932}});
  const errors=[],writes=[];page.on('pageerror',e=>errors.push(e.message));
  const client='https://claude.ai/oauth/mcp-oauth-client-metadata';
  const q=new URLSearchParams({client_id:client,sig:'fictional-ui-signature',exp:'9999999999'});
  for(const k of ['client_id','exp','ba_param'])q.append('ba_param',k);
  let hasJournal=false,read=false,write=false,prefs={unitSystem:'imperial',timezone:'UTC',saved:false};
  await page.route('https://awg.fixture/**',async route=>{
   const p=new URL(route.request().url()).pathname;
   if(p==='/consent')return route.fulfill({contentType:'text/html',body:fs.readFileSync(root+'/index.html')});
   if(p==='/returned')return route.fulfill({contentType:'text/html',body:'<h1>Returned to assistant</h1>'});
   if(p.startsWith('/assets/'))return route.fulfill({contentType:p.endsWith('.js')?'application/javascript':'text/css',body:fs.readFileSync(root+p)});
   const body=route.request().method()==='POST'?route.request().postDataJSON():null;
   if(p==='/api/assistant-onboarding')return route.fulfill({json:{mode:'personal',hasJournal,blocked:false,collection:hasJournal,sharing:read||write,read,write,policyVersion:'personal-fixture',preferences:prefs,ready:hasJournal&&prefs.saved&&(read||write),provider:'claude',providerName:'Claude'}});
   if(body)writes.push({p,body});
   if(p==='/api/preferences'){prefs={...body,saved:true};return route.fulfill({json:prefs});}
   if(p==='/api/personal'){
    if(body.action==='accept_collection'){assert.equal(body.adultSelf,true);assert.equal(body.usResident,true);hasJournal=true;}
    if(body.action==='set_assistant'){assert.ok(hasJournal);assert.equal(body.provider,'claude');assert.equal(body.providerConsentVersion,'anthropic-2026-12-31-v1');read=body.read;write=body.write;}
    return route.fulfill({json:{hasJournal}});
   }
   if(p==='/api/auth/oauth2/consent'){assert.ok(hasJournal&&read&&write&&prefs.saved);assert.equal(body.accept,true);assert.equal(new URLSearchParams(body.oauth_query).get('client_id'),client);return route.fulfill({json:{redirect:true,url:'https://awg.fixture/returned'}});}
   return route.fulfill({json:{}});
  });
  await page.goto('https://awg.fixture/consent?'+q);
  const submit=page.getByRole('button',{name:'Set up journal and connect'});
  await submit.waitFor();
  assert.equal(await submit.isDisabled(),true);
  for(const label of [/I am 18 or older/,/I separately agree/,/Allow reading/,/Allow logging/]){const c=page.getByLabel(label);assert.equal(await c.isChecked(),false);await c.check();}
  await page.getByLabel('Measurement system').selectOption('metric');
  await page.getByLabel('Timezone').fill('America/Los_Angeles');
  await submit.click();
  await page.getByRole('heading',{name:'Returned to assistant'}).waitFor();
  assert.deepEqual(writes.map(r=>r.body.action||r.p),['/api/preferences','accept_collection','set_assistant','/api/auth/oauth2/consent']);
  assert.equal(prefs.unitSystem,'metric');
  assert.deepEqual(errors,[]);
  console.log('PASS: new user accepts separate collection/sharing, sets preferences, creates journal, and returns to assistant without dashboard');
 }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exit(1)});
