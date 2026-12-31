import {Miniflare,convertV4MiniflareOptions} from "miniflare";
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
import {importJWK,SignJWT} from "jose";
const origin="https://awg.dev";
const claudeMode=process.env.AWG_STACK_CLAUDE_MODE==="1";
const caregiverMode=process.env.AWG_STACK_CAREGIVER_MODE==="1";
const grokMode=process.env.AWG_STACK_GROK_MODE==="1";
const realMode=grokMode||claudeMode||process.env.AWG_STACK_REAL_MODE==="1";
const root=process.env.AWG_STACK_DIR??"/tmp/awg-auth-stack";
const key=Buffer.from(crypto.getRandomValues(new Uint8Array(32))).toString("base64url");
const actor="user_local_fixture",otherActor="user_local_fixture_other";
const mf=new Miniflare(convertV4MiniflareOptions({rootPath:root,workers:[
{name:"awg",modules:[{type:"ESModule",path:"awg/index.js"},{type:"CompiledWasm",path:"awg/index_bg.wasm"}],compatibilityDate:"2026-12-30",d1Databases:{AWG_DB:"local-awesome-fictional-db",AWG_PRIVACY:"local-private-ledger"},serviceBindings:{AWG_AUTH:"auth",AWG_AUTH_VERIFY:{name:"auth",entrypoint:"VerifyIdentity"}},bindings:{AWG_CAREGIVER_MODE:caregiverMode?"enabled":"",AWG_CLAUDE_MCP_MODE:claudeMode?"enabled":"",AWG_GROK_DEMO_MODE:grokMode?"enabled":"",AWG_PERSONAL_MODE:realMode?"enabled":"test",AWG_PERSONAL_MCP_MODE:realMode?"enabled":"",AWG_PERSONAL_TEST_OWNERS:realMode?"":actor+","+otherActor,AWG_PERSONAL_KEK_RING:JSON.stringify({active:"local1",keys:{local1:key}})},ratelimits:{AWG_RATE:{namespace_id:"42",simple:{limit:120,period:60}}}},
{name:"auth",modules:true,scriptPath:"auth/worker.js",compatibilityDate:"2026-12-30",compatibilityFlags:["nodejs_compat"],d1Databases:{AUTH_DB:"local-auth-db"},bindings:{AUTH_ORIGIN:origin,BETTER_AUTH_SECRET:"fictional-stack-test-secret-at-least-32-bytes-only",AUTH_ALLOW_NEW_ACCOUNTS:"true",AUTH_FROM:"auth@example.invalid"},email:{send_email:[{name:"AUTH_EMAIL",allowed_destination_addresses:["fixture@example.invalid","other-fixture@example.invalid","stranger@example.invalid"],allowed_sender_addresses:["auth@example.invalid"]}]}}
]}));
try{
 for(const [binding,worker,sql] of [["AWG_DB","awg","primary"],["AWG_PRIVACY","awg","ledger"],["AUTH_DB","auth","auth"]]){
  const db=await mf.getD1Database(binding,worker); const arr=JSON.parse(await readFile(root+"/"+sql+".json","utf8"));
  for(const stmt of arr){await db.prepare(stmt).run()}
 }
 const get=(path,cookie)=> mf.dispatchFetch(origin+path,{headers:cookie?{cookie}:{}});
 const post=(path,body,cookie)=>mf.dispatchFetch(origin+path,{method:"POST",headers:{origin,"content-type":"application/json",...(cookie?{cookie}:{})},body:JSON.stringify(body)});
 assert.equal((await get("/health")).status,200);
 const llms=await get("/llms.txt");assert.equal(llms.status,200);assert.match(llms.headers.get("content-type"),/^text\/plain/);const guide=await llms.text();assert.match(guide,/^# AWG/);assert.ok(guide.includes("https://awg.dev/mcp"));assert.doesNotMatch(guide,/\bdemo\b/i);assert.match(guide,/Private access is supported for ChatGPT and Claude/);
 const home=await (await get("/")).text();assert.match(home,/<link rel="describedby" href="\/llms.txt"/);assert.doesNotMatch(home,/\bdemo\b/i);assert.match(home,/Review https:\/\/awg.dev\/llms.txt for setup guidance/);
 assert.equal((await post("/llms.txt",{})).status,405);

 const cryptoReadiness=await get("/health/crypto");assert.equal(cryptoReadiness.status,200);assert.deepEqual(await cryptoReadiness.json(),{status:"ok",synthetic_only:true});
 assert.equal((await get("/internal/verify")).status,404);
 assert.equal((await get("/api/session")).status,401);
 assert.equal((await get("/api/preferences")).status,401);
 const meta=await get("/.well-known/oauth-protected-resource/mcp");
 const metadata=await meta.json();assert.equal(metadata.authorization_servers[0],origin+"/api/auth");assert.equal(metadata.resource,origin+"/mcp");
 assert.equal((await get("/.well-known/oauth-authorization-server/api/auth")).status,200);
 const client=grokMode?"https://grok.com/oauth/mcp-client.json":claudeMode?"https://claude.ai/oauth/mcp-oauth-client-metadata":"https://chatgpt.com/oauth/client.json", cb=grokMode?"https://grok.com/connectors-oauth-exchange-code/":claudeMode?"https://claude.ai/api/mcp/auth_callback":"https://chatgpt.com/connector_platform_oauth_redirect";
 const setupPath="/api/assistant-onboarding?client_id="+encodeURIComponent(client);
 const verifier="fictional-test-pkce-verifier-1234567890123456789";
 const challenge=Buffer.from(await crypto.subtle.digest("SHA-256",new TextEncoder().encode(verifier))).toString("base64url");
 const query=new URLSearchParams({client_id:client,response_type:"code",redirect_uri:cb,scope:"openid offline_access",resource:origin+"/mcp",code_challenge:challenge,code_challenge_method:"S256",state:"fictional-state"});
 const authStart=await mf.dispatchFetch(origin+"/api/auth/oauth2/authorize?"+query,{redirect:"manual"});assert.equal(authStart.status,302);
 const signIn=new URL(authStart.headers.get("location"),origin);assert.equal(signIn.pathname,"/sign-in");assert.ok(signIn.searchParams.has("sig"));
 if(!grokMode)assert.match(signIn.searchParams.get("prompt"),/consent/);
 const signed=signIn.search.slice(1);
 const account={name:"Fictional User",email:"fixture@example.invalid",password:"fictional-stack-password-1234"};
 const signup=await post("/api/auth/sign-up/email",{...account,callbackURL:origin+"/sign-in?"+signed,oauth_query:signed});assert.equal(signup.status,200,await signup.clone().text());
 const db=await mf.getD1Database("AUTH_DB","auth");await db.prepare('UPDATE "user" SET emailVerified=1 WHERE email=?').bind(account.email).run();
 const login=await post("/api/auth/sign-in/email",{email:account.email,password:account.password,callbackURL:origin+"/consent?"+signed,oauth_query:signed});assert.equal(login.status,200,await login.clone().text());const loginReply=await login.json();assert.ok(loginReply.url,"sign-in must return OAuth consent continuation");
 const cookie=login.headers.getSetCookie().map(x=>x.split(";")[0]).join("; ");
 assert.equal((await get("/api/session",cookie)).status,200);
 const prefs=await post("/api/preferences",{unitSystem:"metric",timezone:"America/Los_Angeles"},cookie);assert.equal(prefs.status,200,await prefs.clone().text());
 assert.equal((await (await get("/api/preferences",cookie)).json()).unitSystem,"metric");
 const bad=await mf.dispatchFetch(origin+"/api/preferences",{method:"POST",headers:{origin:"https://elsewhere.invalid",cookie,"content-type":"application/json"},body:JSON.stringify({unitSystem:"imperial",timezone:"UTC"})});assert.equal(bad.status,403);
 assert.equal((await get("/api/personal",cookie)).status,realMode?200:404);
 const read=await post("/mcp",{jsonrpc:"2.0",id:1,method:"tools/list"},cookie);assert.equal(read.status,401);
 assert.doesNotMatch(read.headers.get("www-authenticate"),/invalid_token/);
 const invalidBearer=await mf.dispatchFetch(origin+"/mcp",{method:"POST",headers:{authorization:"Bearer fictional-invalid-token","content-type":"application/json"},body:JSON.stringify({jsonrpc:"2.0",id:1,method:"tools/list"})});assert.equal(invalidBearer.status,401);assert.match(invalidBearer.headers.get("www-authenticate"),/error="invalid_token"/);

 const loc=new URL(loginReply.url,origin);
 assert.equal(loc.pathname,"/consent");
 const checklist=await get(setupPath,cookie);assert.equal(checklist.status,200);const choice=await checklist.json();assert.equal(choice.collection,false);assert.equal(choice.sharing,false);assert.equal(choice.ready,grokMode);if(realMode&&!grokMode)assert.equal(choice.hasJournal,false);
 if(!grokMode){
 const incomplete=await post("/api/auth/oauth2/consent",{accept:true,oauth_query:loc.search.slice(1)},cookie);assert.equal(incomplete.status,403);
 const acceptedCollection=await post(realMode?"/api/personal":"/api/pilot",realMode?{action:"accept_collection",policyVersion:choice.policyVersion,adultSelf:true,usResident:true}:{action:"set_consent",choice:"collection",state:"accepted",version:choice.policyVersion},cookie);assert.equal(acceptedCollection.status,200);
 assert.equal((await post("/api/auth/oauth2/consent",{accept:true,oauth_query:loc.search.slice(1)},cookie)).status,403);
 if(claudeMode){
  assert.equal((await post("/api/personal",{action:"set_assistant",provider:"chatgpt",read:true,write:true,acknowledged:true,policyVersion:choice.policyVersion},cookie)).status,200);
  assert.equal((await post("/api/auth/oauth2/consent",{accept:true,oauth_query:loc.search.slice(1)},cookie)).status,403,"ChatGPT grant must not approve Claude");
  assert.equal((await post("/api/personal",{action:"set_assistant",provider:"claude",read:true,write:true,acknowledged:true,policyVersion:choice.policyVersion},cookie)).status,403,"Claude notice version required");
 }
 const acceptedSharing=await post(realMode?"/api/personal":"/api/pilot",realMode?{action:"set_assistant",provider:claudeMode?"claude":"chatgpt",providerConsentVersion:claudeMode?"anthropic-2026-12-31-v1":undefined,policyVersion:choice.policyVersion,read:true,write:true,acknowledged:true}:{action:"set_consent",choice:"sharing",state:"accepted",version:choice.policyVersion},cookie);assert.equal(acceptedSharing.status,200);
 const ready=await (await get(setupPath,cookie)).json();assert.equal(ready.ready,true);if(realMode)assert.equal(ready.hasJournal,true);
 }else{assert.equal(choice.mode,"public-demo");}
 const consent=await post("/api/auth/oauth2/consent",{accept:true,oauth_query:loc.search.slice(1)},cookie);assert.equal(consent.status,200,await consent.clone().text());
 const callback=new URL((await consent.json()).url);assert.equal(callback.origin,new URL(cb).origin);assert.equal(callback.pathname,new URL(cb).pathname);const code=callback.searchParams.get("code");assert.ok(code);
 if(!grokMode){const reconnect=await mf.dispatchFetch(origin+"/api/auth/oauth2/authorize?"+query,{headers:{cookie},redirect:"manual"});assert.equal(reconnect.status,302);assert.equal(new URL(reconnect.headers.get("location"),origin).pathname,"/consent","prior OAuth consent must not skip AWG onboarding");}
 console.log("PASS: assistant-first signup and sign-in continue to onboarding; no dashboard visit");
 const fixture=JSON.parse(await readFile(root+"/client-test-fixture.json","utf8"));
 const tokenUrl=origin+"/api/auth/oauth2/token"; const signKey=await importJWK(fixture.privateJwk,"RS256");
 const signedAssertion=()=>new SignJWT({}).setProtectedHeader({alg:"RS256",kid:fixture.kid}).setIssuer(client).setSubject(client).setAudience(tokenUrl).setIssuedAt().setExpirationTime("2m").setJti(crypto.randomUUID()).sign(signKey);
 const redeem=(extra)=>mf.dispatchFetch(tokenUrl,{method:"POST",headers:{"content-type":"application/x-www-form-urlencoded"},body:new URLSearchParams({grant_type:"authorization_code",client_id:client,code,code_verifier:verifier,redirect_uri:cb,resource:origin+"/mcp",...extra})});
 if(!claudeMode&&!grokMode)assert.notEqual((await redeem({})).status,200);
 const exchange=await redeem((claudeMode||grokMode)?{}:{client_assertion_type:"urn:ietf:params:oauth:client-assertion-type:jwt-bearer",client_assertion:await signedAssertion()});
 assert.equal(exchange.status,200,await exchange.clone().text());const tokens=await exchange.json();
 assert.equal(tokens.expires_in,3600);assert.ok(tokens.refresh_token);
 const renew=await mf.dispatchFetch(tokenUrl,{method:"POST",headers:{"content-type":"application/x-www-form-urlencoded"},body:new URLSearchParams({grant_type:"refresh_token",client_id:client,refresh_token:tokens.refresh_token,...((claudeMode||grokMode)?{}:{client_assertion_type:"urn:ietf:params:oauth:client-assertion-type:jwt-bearer",client_assertion:await signedAssertion()})})});
 assert.equal(renew.status,200,await renew.clone().text());const renewed=await renew.json();assert.equal(renewed.expires_in,3600);assert.ok(renewed.refresh_token&&renewed.refresh_token!==tokens.refresh_token);
 // Use renewed tokens for the remaining access, cross-account, and revocation checks.
 tokens.access_token=renewed.access_token;tokens.refresh_token=renewed.refresh_token;
 console.log("PASS: 60-minute OAuth access and noninteractive rotating refresh");

 const tool=(path,token,method,params)=>mf.dispatchFetch(origin+path,{method:"POST",headers:{"content-type":"application/json",authorization:"Bearer "+token},body:JSON.stringify({jsonrpc:"2.0",id:1,method,params})});
 const listed=await tool("/mcp",tokens.access_token,"tools/list",{});assert.equal(listed.status,200,await listed.clone().text());const catalog=(await listed.json()).result.tools;assert.equal(catalog.length,caregiverMode?5:realMode?2:15);
 if(grokMode){assert.deepEqual(catalog.map(t=>t.name).sort(),["get_demo_records","get_demo_summary"]);const denied=await tool("/mcp",tokens.access_token,"tools/call",{name:"get_my_personal_records",arguments:{}});assert.ok((await denied.json()).error);const deniedWrite=await tool("/mcp",tokens.access_token,"tools/call",{name:"log_my_personal_record",arguments:{}});assert.ok((await deniedWrite.json()).error);const primary=await mf.getD1Database("AWG_DB","awg");assert.equal((await primary.prepare("SELECT COUNT(*) n FROM personal_journals").first()).n,0);assert.equal((await primary.prepare("SELECT COUNT(*) n FROM personal_assistant_grants").first()).n,0);assert.equal((await post("/api/personal",{action:"accept_collection",policyVersion:"personal-2026-12-31-v2",adultSelf:true,usResident:true},cookie)).status,200);
assert.equal((await post("/api/personal",{action:"set_assistant",provider:"grok",read:true,write:true,acknowledged:true,policyVersion:"personal-2026-12-31-v2"},cookie)).status,400);
assert.equal((await post("/api/personal",{action:"set_assistant",provider:"chatgpt",read:true,write:true,acknowledged:true,policyVersion:"personal-2026-12-31-v2"},cookie)).status,200);
assert.equal((await post("/api/personal",{action:"log",entry:{kind:"journal",at:"2026-12-30T00:00:00Z",text:"FICTIONAL EXISTING OWNER JOURNAL",idempotencyKey:crypto.randomUUID()}},cookie)).status,200);
const anotherDenied=await tool("/mcp",tokens.access_token,"tools/call",{name:"get_my_personal_records",arguments:{}});assert.ok((await anotherDenied.json()).error);
const publicDemo=await tool("/mcp",tokens.access_token,"tools/call",{name:"get_demo_records",arguments:{}});assert.doesNotMatch(await publicDemo.text(),/FICTIONAL EXISTING OWNER JOURNAL/);
assert.equal((await post("/api/personal",{action:"delete",confirm:"DELETE PERSONAL JOURNAL"},cookie)).status,200);
console.log("PASS: Grok exact OAuth callback and PKCE; only read-only public fictional tools even with existing owner journal and ChatGPT grant");}
 if(realMode&&!grokMode){assert.deepEqual(catalog.map(t=>t.name).sort(),(caregiverMode?["get_my_personal_records","get_shared_journal_records","list_my_shared_journals","log_my_personal_record","log_shared_journal_record"]:["get_my_personal_records","log_my_personal_record"])); const legacy=await tool("/mcp",tokens.access_token,"tools/call",{name:"get_my_test_records",arguments:{}});assert.equal((await legacy.json()).result.isError,true); console.log("PASS: public real-mode OAuth onboarding, isolated production catalog, legacy tool denied");}
 assert.equal((await tool("/mcp/journal-v2",tokens.access_token,"tools/list",{})).status,401);
 assert.equal((await tool("/mcp/journal",tokens.access_token,"tools/list",{})).status,401);
 assert.equal((await tool("/mcp",tokens.id_token,"tools/list",{})).status,401);
 assert.equal((await tool("/mcp",tokens.access_token.slice(0,-3)+"bad","tools/list",{})).status,401);

 if(caregiverMode){
   const makeAccount=async(email)=>{
    const name="Fictional Sharing Account",password="fictional-sharing-password-1234";
    assert.equal((await post("/api/auth/sign-up/email",{name,email,password})).status,200);
    await db.prepare('UPDATE "user" SET emailVerified=1 WHERE email=?').bind(email).run();
    const login=await post("/api/auth/sign-in/email",{email,password});assert.equal(login.status,200);
    return login.headers.getSetCookie().map(x=>x.split(";")[0]).join("; ");
   };
   const owner=await makeAccount("other-fixture@example.invalid"), stranger=await makeAccount("stranger@example.invalid");
   const personal=(c,a)=>post("/api/personal",a,c), share=(c,a)=>post("/api/sharing",a,c);
   const ok=async r=>{assert.equal(r.status,200,await r.clone().text());return r.json()};
   const collection={action:"accept_collection",policyVersion:choice.policyVersion,adultSelf:true,usResident:true};
   await ok(await personal(owner,collection));
   const entry=(text,at=new Date().toISOString())=>({kind:"journal",at,text,idempotencyKey:crypto.randomUUID()});
   await ok(await personal(owner,{action:"log",entry:entry("FICTIONAL OLD PRIVATE NOTE","2026-12-30T00:00:00Z")}));
   const prefs=(await ok(await get("/api/sharing",owner))).policyVersion;
   const invite=async(read,write,includeHistory,cl=true)=>ok(await share(owner,{action:"invite",email:account.email,journalLabel:"Fictional owner",caregiverLabel:"Fictional caregiver",read,write,includeHistory,chatgpt:false,claude:cl,acknowledged:true,providerAcknowledged:cl,policyVersion:prefs}));
   const codeOf=i=>new URL(i.inviteUrl).hash.slice(8);
   const accept=(i,cl=true)=>share(cookie,{action:"accept_invite",code:codeOf(i),adult:true,acknowledged:true,claude:cl,providerAcknowledged:cl,policyVersion:prefs});
   const invite1=await invite(true,true,false);
   assert.equal((await share(stranger,{action:"inspect_invite",code:codeOf(invite1)})).status,404);
   assert.equal((await share(stranger,{action:"accept_invite",code:codeOf(invite1),adult:true,acknowledged:true,policyVersion:prefs})).status,404);
   const inspected=await ok(await share(cookie,{action:"inspect_invite",code:codeOf(invite1)}));assert.equal(inspected.includeHistory,false);
   await ok(await accept(invite1));assert.equal((await accept(invite1)).status,404);
   assert.equal((await share(stranger,{action:"read",share_id:invite1.share_id})).status,403);
   assert.equal((await ok(await share(cookie,{action:"read",share_id:invite1.share_id}))).records.length,0);
   const added={...entry("FICTIONAL CAREGIVER NOTE"),reportedBy:"owner_reported"};
   const receipt=await ok(await share(cookie,{action:"log",share_id:invite1.share_id,entry:added}));assert.equal(receipt.saved,true);assert.equal(receipt.record,undefined);
   await ok(await share(cookie,{action:"log",share_id:invite1.share_id,entry:added}));
   const shared=await ok(await share(cookie,{action:"read",share_id:invite1.share_id}));
   assert.equal(shared.records.length,1);assert.match(JSON.stringify(shared),/FICTIONAL CAREGIVER NOTE/);assert.match(JSON.stringify(shared),/Fictional caregiver/);assert.doesNotMatch(JSON.stringify(shared),/FICTIONAL OLD PRIVATE NOTE/);
   assert.doesNotMatch(await (await get("/api/personal",cookie)).text(),/FICTIONAL CAREGIVER NOTE/);
   assert.match(await (await get("/api/personal",owner)).text(),/FICTIONAL CAREGIVER NOTE/);
   const primary=await mf.getD1Database("AWG_DB","awg");
   assert.doesNotMatch(JSON.stringify(await primary.prepare("SELECT encrypted_meta FROM personal_caregiver_access").all()),/Fictional caregiver|fixture@example.invalid/);
   assert.doesNotMatch(JSON.stringify(await primary.prepare("SELECT resource_json FROM personal_records").all()),/FICTIONAL CAREGIVER NOTE/);
   const call=async(name,args={})=>{const r=await tool("/mcp",tokens.access_token,"tools/call",{name,arguments:args});assert.equal(r.status,200);return (await r.json()).result};
   assert.match(JSON.stringify(await call("list_my_shared_journals")),/Fictional owner/);
   assert.match(JSON.stringify(await call("get_shared_journal_records",{shareId:invite1.share_id})),/FICTIONAL CAREGIVER NOTE/);
   const mcpEntry={...entry("FICTIONAL CAREGIVER MCP"),reportedBy:"observed",shareId:invite1.share_id};
   assert.equal((await call("log_shared_journal_record",mcpEntry)).isError,false);
   await ok(await share(owner,{action:"revoke",share_id:invite1.share_id}));
   assert.equal((await share(cookie,{action:"read",share_id:invite1.share_id})).status,403);
   assert.equal((await call("get_shared_journal_records",{shareId:invite1.share_id})).isError,true);
   assert.equal((await call("log_shared_journal_record",mcpEntry)).isError,true);
   const invite2=await invite(false,true,false);await ok(await accept(invite2));
   assert.equal((await share(cookie,{action:"read",share_id:invite2.share_id})).status,403);
   assert.equal((await call("get_shared_journal_records",{shareId:invite2.share_id})).isError,true);
   assert.equal((await ok(await share(cookie,{action:"log",share_id:invite2.share_id,entry:{...entry("FICTIONAL LOG ONLY"),reportedBy:"observed"}}))).saved,true);
   await ok(await share(owner,{action:"revoke",share_id:invite2.share_id}));
   const invite3=await invite(true,false,true,false);await ok(await accept(invite3,false));
   assert.match(JSON.stringify(await ok(await share(cookie,{action:"read",share_id:invite3.share_id}))),/FICTIONAL OLD PRIVATE NOTE/);
   assert.equal((await call("get_shared_journal_records",{shareId:invite3.share_id})).isError,true);
   assert.equal((await share(cookie,{action:"log",share_id:invite3.share_id,entry:added})).status,403);
   await ok(await personal(owner,{action:"delete",confirm:"DELETE PERSONAL JOURNAL"}));
   assert.equal((await share(cookie,{action:"read",share_id:invite3.share_id})).status,403);
   const ledger=await mf.getD1Database("AWG_PRIVACY","awg");
   assert.equal((await ledger.prepare("SELECT COUNT(*) n FROM personal_caregiver_followups").first()).n,1);
   console.log("PASS: caregiver invitation identity binding, history opt-in, read/write isolation, attribution, ciphertext, MCP provider scope, revocation and owner deletion");
 }
 if(claudeMode){
  const params={name:"log_my_personal_record",arguments:{kind:"journal",at:"2026-12-30T00:00:00Z",text:"FICTIONAL CLAUDE TEST ONLY",idempotencyKey:crypto.randomUUID()}};
  const read=()=>tool("/mcp",tokens.access_token,"tools/call",{name:"get_my_personal_records",arguments:{}});
  assert.equal((await (await tool("/mcp",tokens.access_token,"tools/call",params)).json()).result.isError,false);
  assert.match((await (await read()).json()).result.content[0].text,/FICTIONAL CLAUDE TEST ONLY/);
  const primary=await mf.getD1Database("AWG_DB","awg");assert.doesNotMatch((await primary.prepare("SELECT resource_json FROM personal_records").first()).resource_json,/FICTIONAL CLAUDE TEST ONLY/);
  assert.equal((await post("/api/personal",{action:"set_assistant",provider:"claude",read:false,write:false,policyVersion:choice.policyVersion},cookie)).status,200);
  assert.equal((await (await read()).json()).result.isError,true);
  const state=await (await get("/api/personal",cookie)).json();assert.equal(state.assistants.chatgpt.read,true);
  assert.equal((await post("/api/personal",{action:"delete",confirm:"DELETE PERSONAL JOURNAL"},cookie)).status,200);
  const ledger=await mf.getD1Database("AWG_PRIVACY","awg");assert.equal((await ledger.prepare("SELECT COUNT(*) n FROM personal_additional_recipient_followups WHERE recipient='anthropic'").first()).n,caregiverMode?2:1);
  assert.equal((await ledger.prepare("SELECT COUNT(*) n FROM personal_deletion_followups WHERE recipient='chatgpt'").first()).n,0);
  assert.equal((await primary.prepare("SELECT COUNT(*) n FROM personal_records").first()).n,0);
  console.log("PASS: Claude public PKCE OAuth, no ChatGPT grant reuse, encrypted fictional read/write, provider revocation and independent Anthropic deletion followup");
 }
 if(!realMode){
 // Separate local disposable fixture. Explicit mapping into test-only
 // allowlist; never link to an actual production user or use a real key.
 const user=await db.prepare('SELECT id FROM "user" WHERE email=?').bind(account.email).first();
 await db.prepare("INSERT INTO awg_identity_map (better_auth_id,actor) VALUES (?,?)").bind(user.id,actor).run();
 const state=await get("/api/personal",cookie);assert.equal(state.status,200,await state.clone().text());const st=await state.json();assert.equal(st.testMode,true);
 const enable=await post("/api/personal",{action:"accept_collection",policyVersion:st.policyVersion,adultSelf:true,usResident:false},cookie);assert.equal(enable.status,200,await enable.clone().text());
 const grant=await post("/api/personal",{action:"set_assistant",policyVersion:st.policyVersion,read:true,write:true,acknowledged:true},cookie);assert.equal(grant.status,200,await grant.clone().text());
 const params={name:"log_my_personal_record",arguments:{kind:"journal",at:"2026-12-30T00:00:00Z",text:"FICTIONAL AWG MCP fixture",idempotencyKey:crypto.randomUUID()}};
 const write=await tool("/mcp",tokens.access_token,"tools/call",params);assert.equal(write.status,200,await write.clone().text());let w=await write.json();assert.notEqual(w.result.isError,true,JSON.stringify(w));
 const readback=await tool("/mcp",tokens.access_token,"tools/call",{name:"get_my_personal_records",arguments:{}});assert.equal(readback.status,200);let r=await readback.json();assert.match(r.result.content[0].text,/FICTIONAL AWG MCP fixture/);
 const primary=await mf.getD1Database("AWG_DB","awg");
 const stored=await primary.prepare("SELECT kind, resource_json, request_hash FROM personal_records").first();assert.equal(stored.kind,"encrypted");assert.doesNotMatch(stored.resource_json,/FICTIONAL AWG MCP fixture/);assert.equal(JSON.parse(stored.resource_json).schema,"awg-personal-a256gcm-v1");assert.equal(stored.request_hash.length,43);
 assert.equal((await primary.prepare("SELECT COUNT(*) n FROM personal_journal_keys").first()).n,1);
 // A second independently signed-in, verified fixture must not see the first
 // owner's encrypted data. All addresses, credentials and values are fabricated
 // local Miniflare fixtures, not actual accounts or email deliveries.
 const secondAccount={name:"Fictional Other",email:"other-fixture@example.invalid",password:"fictional-other-password-1234"};
 const secondSignup=await post("/api/auth/sign-up/email",secondAccount);assert.equal(secondSignup.status,200,await secondSignup.clone().text());
 const otherUser=await db.prepare('SELECT id FROM "user" WHERE email=?').bind(secondAccount.email).first();
 await db.prepare('UPDATE "user" SET emailVerified=1 WHERE id=?').bind(otherUser.id).run();
 const secondLogin=await post("/api/auth/sign-in/email",{email:secondAccount.email,password:secondAccount.password});assert.equal(secondLogin.status,200);
 const otherCookie=secondLogin.headers.getSetCookie().map(x=>x.split(";")[0]).join("; ");
 await db.prepare("INSERT INTO awg_identity_map (better_auth_id,actor) VALUES (?,?)").bind(otherUser.id,otherActor).run();
 const secondState=await get("/api/personal",otherCookie);assert.equal(secondState.status,200);assert.equal((await secondState.json()).hasJournal,false);
 assert.equal((await post("/api/personal",{action:"accept_collection",policyVersion:st.policyVersion,adultSelf:true,usResident:false},otherCookie)).status,200);
 const secondRead=await get("/api/personal",otherCookie);assert.equal(secondRead.status,200);assert.doesNotMatch(await secondRead.text(),/FICTIONAL AWG MCP fixture/);
 const firstRead=await get("/api/personal",cookie);assert.match(await firstRead.text(),/FICTIONAL AWG MCP fixture/);
 const original=await primary.prepare("SELECT owner_hash FROM personal_records").first();
 assert.equal((await primary.prepare("SELECT COUNT(*) n FROM personal_journals").first()).n,2);
 const secondDelete=await post("/api/personal",{action:"delete",confirm:"DELETE PERSONAL JOURNAL"},otherCookie);assert.equal(secondDelete.status,200);
 assert.equal((await primary.prepare("SELECT COUNT(*) n FROM personal_records").first()).n,1);
 // Capture a fabricated old primary snapshot with the still-approved grant,
 // encrypted record and wrapped DEK; never snapshot the independent ledger.
 const tables=["personal_journals","personal_assistant_grants","personal_journal_keys","personal_records"];
 const oldRows={};for(const t of tables)oldRows[t]=(await primary.prepare("SELECT * FROM "+t+" WHERE owner_hash=?").bind(original.owner_hash).all()).results;
 const oldEpoch=(await primary.prepare("SELECT epoch FROM privacy_epoch WHERE singleton=1").first()).epoch;
 const revoke=await post("/api/personal",{action:"set_assistant",policyVersion:st.policyVersion,read:false,write:false},cookie);assert.equal(revoke.status,200,await revoke.clone().text());
 const denied=await tool("/mcp",tokens.access_token,"tools/call",{name:"get_my_personal_records",arguments:{}});assert.equal((await denied.json()).result.isError,true);
 const deletion=await post("/api/personal",{action:"delete",confirm:"DELETE PERSONAL JOURNAL"},cookie);assert.equal(deletion.status,200,await deletion.clone().text());
 for(const table of ["personal_records","personal_journals","personal_journal_keys","personal_assistant_grants"])assert.equal((await primary.prepare("SELECT COUNT(*) n FROM "+table).first()).n,0,table);
 // Simulate restoring an older personal-data database in a disposable local
 // instance. Even if the old ciphertext + wrapped DEK + grant return AND a
 // still-valid old auth session/token exists, current independent deletion
 // authority must prevent reads or writes. This does not modify remote D1.
 const ledger=await mf.getD1Database("AWG_PRIVACY","awg");
 const currentEpoch=(await ledger.prepare("SELECT epoch FROM authority WHERE singleton=1").first()).epoch;assert.ok(currentEpoch>oldEpoch);
 assert.equal((await ledger.prepare("SELECT COUNT(*) n FROM personal_deletions WHERE owner_hash=? AND active_purged_at IS NOT NULL").bind(original.owner_hash).first()).n,1);
 for(const t of tables){for(const row of oldRows[t]){const columns=Object.keys(row);await primary.prepare("INSERT INTO "+t+" ("+columns.join(",")+") VALUES ("+columns.map(()=>"?").join(",")+")").bind(...Object.values(row)).run();}}
 await primary.prepare("UPDATE privacy_epoch SET epoch=? WHERE singleton=1").bind(oldEpoch).run();
 assert.equal((await primary.prepare("SELECT COUNT(*) n FROM personal_records").first()).n,1);
 assert.equal((await primary.prepare("SELECT COUNT(*) n FROM personal_journal_keys").first()).n,1);
 const restoredRead=await get("/api/personal",cookie);assert.equal(restoredRead.status,503);assert.doesNotMatch(await restoredRead.text(),/FICTIONAL AWG MCP fixture/);
 const restoredMcp=await tool("/mcp",tokens.access_token,"tools/call",{name:"get_my_personal_records",arguments:{}});const blockedBody=await restoredMcp.text();assert.doesNotMatch(blockedBody,/FICTIONAL AWG MCP fixture/);assert.ok(restoredMcp.status>=400||JSON.parse(blockedBody).result?.isError===true);
 const restoredWrite=await tool("/mcp",tokens.access_token,"tools/call",{name:"log_my_personal_record",arguments:{...params.arguments,idempotencyKey:crypto.randomUUID()}});const deniedWrite=await restoredWrite.text();assert.ok(restoredWrite.status>=400||JSON.parse(deniedWrite).result?.isError===true);
 assert.equal((await primary.prepare("SELECT COUNT(*) n FROM personal_records").first()).n,1);
 // Defense in depth: even if an operator erroneously matches the epoch in
 // this throwaway snapshot, the authoritative tombstone still blocks payloads.
 await primary.prepare("UPDATE privacy_epoch SET epoch=? WHERE singleton=1").bind(currentEpoch).run();
 const tombstoneState=await get("/api/personal",cookie);assert.equal(tombstoneState.status,200);const tombstoneBody=await tombstoneState.text();assert.equal(JSON.parse(tombstoneBody).deleted,true);assert.doesNotMatch(tombstoneBody,/FICTIONAL AWG MCP fixture/);
 const tombstoneRead=await tool("/mcp",tokens.access_token,"tools/call",{name:"get_my_personal_records",arguments:{}});const tombstoneMcp=await tombstoneRead.text();assert.doesNotMatch(tombstoneMcp,/FICTIONAL AWG MCP fixture/);assert.ok(tombstoneRead.status>=400||JSON.parse(tombstoneMcp).result?.isError===true);
 console.log("PASS: signed OAuth, two-account separation, encrypted fictional read/write, revocation, deletion, and restored ciphertext/DEK/old grants blocked by independent authority");
 }
}finally{await mf.dispose()}
