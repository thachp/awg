import {Miniflare,convertV4MiniflareOptions} from "miniflare";
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
import {importJWK,SignJWT} from "jose";
const origin="https://awg.dev";
const root=process.env.AWG_STACK_DIR??"/tmp/awg-auth-stack";
const key=Buffer.from(crypto.getRandomValues(new Uint8Array(32))).toString("base64url");
const actor="user_local_fixture";
const mf=new Miniflare(convertV4MiniflareOptions({rootPath:root,workers:[
{name:"awg",modules:[{type:"ESModule",path:"awg/index.js"},{type:"CompiledWasm",path:"awg/index_bg.wasm"}],compatibilityDate:"2026-12-30",d1Databases:{AWG_DB:"local-awesome-fictional-db",AWG_PRIVACY:"local-private-ledger"},serviceBindings:{AWG_AUTH:"auth",AWG_AUTH_VERIFY:{name:"auth",entrypoint:"VerifyIdentity"}},bindings:{AWG_PERSONAL_MODE:"test",AWG_PERSONAL_TEST_OWNERS:actor,AWG_PERSONAL_KEK_RING:JSON.stringify({active:"local1",keys:{local1:key}})},ratelimits:{AWG_RATE:{namespace_id:"42",simple:{limit:120,period:60}}}},
{name:"auth",modules:true,scriptPath:"auth/worker.js",compatibilityDate:"2026-12-30",compatibilityFlags:["nodejs_compat"],d1Databases:{AUTH_DB:"local-auth-db"},bindings:{AUTH_ORIGIN:origin,BETTER_AUTH_SECRET:"fictional-stack-test-secret-at-least-32-bytes-only",AUTH_ALLOW_NEW_ACCOUNTS:"true",AUTH_FROM:"auth@example.invalid"},email:{send_email:[{name:"AUTH_EMAIL",allowed_destination_addresses:["fixture@example.invalid"],allowed_sender_addresses:["auth@example.invalid"]}]}}
]}));
try{
 for(const [binding,worker,sql] of [["AWG_DB","awg","primary"],["AWG_PRIVACY","awg","ledger"],["AUTH_DB","auth","auth"]]){
  const db=await mf.getD1Database(binding,worker); const arr=JSON.parse(await readFile(root+"/"+sql+".json","utf8"));
  for(const stmt of arr){await db.prepare(stmt).run()}
 }
 const get=(path,cookie)=> mf.dispatchFetch(origin+path,{headers:cookie?{cookie}:{}});
 const post=(path,body,cookie)=>mf.dispatchFetch(origin+path,{method:"POST",headers:{origin,"content-type":"application/json",...(cookie?{cookie}:{})},body:JSON.stringify(body)});
 assert.equal((await get("/health")).status,200);
 assert.equal((await get("/internal/verify")).status,404);
 assert.equal((await get("/api/session")).status,401);
 assert.equal((await get("/api/preferences")).status,401);
 const meta=await get("/.well-known/oauth-protected-resource/mcp/journal");
 assert.equal((await meta.json()).authorization_servers[0],origin+"/api/auth");
 assert.equal((await get("/.well-known/oauth-authorization-server/api/auth")).status,200);
 const account={name:"Fictional User",email:"fixture@example.invalid",password:"fictional-stack-password-1234"};
 const signup=await post("/api/auth/sign-up/email",account);assert.equal(signup.status,200,await signup.clone().text());
 const db=await mf.getD1Database("AUTH_DB","auth");await db.prepare('UPDATE "user" SET emailVerified=1 WHERE email=?').bind(account.email).run();
 const login=await post("/api/auth/sign-in/email",{email:account.email,password:account.password});assert.equal(login.status,200,await login.clone().text());
 const cookie=login.headers.getSetCookie().map(x=>x.split(";")[0]).join("; ");
 assert.equal((await get("/api/session",cookie)).status,200);
 const prefs=await post("/api/preferences",{unitSystem:"metric",timezone:"America/Los_Angeles"},cookie);assert.equal(prefs.status,200,await prefs.clone().text());
 assert.equal((await (await get("/api/preferences",cookie)).json()).unitSystem,"metric");
 const bad=await mf.dispatchFetch(origin+"/api/preferences",{method:"POST",headers:{origin:"https://elsewhere.invalid",cookie,"content-type":"application/json"},body:JSON.stringify({unitSystem:"imperial",timezone:"UTC"})});assert.equal(bad.status,403);
 assert.equal((await get("/api/personal",cookie)).status,404);
 const read=await post("/mcp/journal",{jsonrpc:"2.0",id:1,method:"tools/list"},cookie);assert.equal(read.status,401);
 const client="https://chatgpt.com/oauth/client.json", cb="https://chatgpt.com/connector_platform_oauth_redirect";
 const verifier="fictional-test-pkce-verifier-1234567890123456789";
 const challenge=Buffer.from(await crypto.subtle.digest("SHA-256",new TextEncoder().encode(verifier))).toString("base64url");
 const query=new URLSearchParams({client_id:client,response_type:"code",redirect_uri:cb,scope:"openid offline_access",resource:origin+"/mcp/journal",code_challenge:challenge,code_challenge_method:"S256",state:"fictional-state"});
 const authz=await mf.dispatchFetch(origin+"/api/auth/oauth2/authorize?"+query,{headers:{cookie},redirect:"manual"});
 assert.equal(authz.status,302,await authz.clone().text());
 const loc=new URL(authz.headers.get("location"),origin);
 assert.equal(loc.pathname,"/consent");
 const checklist=await get("/api/assistant-onboarding",cookie);assert.equal(checklist.status,200);const choice=await checklist.json();assert.equal(choice.collection,false);assert.equal(choice.sharing,false);assert.equal(choice.ready,false);
 const incomplete=await post("/api/auth/oauth2/consent",{accept:true,oauth_query:loc.search.slice(1)},cookie);assert.equal(incomplete.status,403);
 const acceptedCollection=await post("/api/pilot",{action:"set_consent",choice:"collection",state:"accepted",version:choice.policyVersion},cookie);assert.equal(acceptedCollection.status,200);
 assert.equal((await post("/api/auth/oauth2/consent",{accept:true,oauth_query:loc.search.slice(1)},cookie)).status,403);
 const acceptedSharing=await post("/api/pilot",{action:"set_consent",choice:"sharing",state:"accepted",version:choice.policyVersion},cookie);assert.equal(acceptedSharing.status,200);
 assert.equal((await (await get("/api/assistant-onboarding",cookie)).json()).ready,true);
 const consent=await post("/api/auth/oauth2/consent",{accept:true,oauth_query:loc.search.slice(1)},cookie);assert.equal(consent.status,200,await consent.clone().text());
 const callback=new URL((await consent.json()).url);assert.equal(callback.origin,"https://chatgpt.com");const code=callback.searchParams.get("code");assert.ok(code);
 const fixture=JSON.parse(await readFile(root+"/client-test-fixture.json","utf8"));
 const tokenUrl=origin+"/api/auth/oauth2/token"; const signKey=await importJWK(fixture.privateJwk,"RS256");
 const signedAssertion=()=>new SignJWT({}).setProtectedHeader({alg:"RS256",kid:fixture.kid}).setIssuer(client).setSubject(client).setAudience(tokenUrl).setIssuedAt().setExpirationTime("2m").setJti(crypto.randomUUID()).sign(signKey);
 const redeem=(extra)=>mf.dispatchFetch(tokenUrl,{method:"POST",headers:{"content-type":"application/x-www-form-urlencoded"},body:new URLSearchParams({grant_type:"authorization_code",client_id:client,code,code_verifier:verifier,redirect_uri:cb,resource:origin+"/mcp/journal",...extra})});
 assert.notEqual((await redeem({})).status,200);
 const clientAssertion=await signedAssertion();
 const exchange=await redeem({client_assertion_type:"urn:ietf:params:oauth:client-assertion-type:jwt-bearer",client_assertion:clientAssertion});
 assert.equal(exchange.status,200,await exchange.clone().text());const tokens=await exchange.json();
 const tool=(path,token,method,params)=>mf.dispatchFetch(origin+path,{method:"POST",headers:{"content-type":"application/json",authorization:"Bearer "+token},body:JSON.stringify({jsonrpc:"2.0",id:1,method,params})});
 const listed=await tool("/mcp/journal",tokens.access_token,"tools/list",{});assert.equal(listed.status,200,await listed.clone().text());assert.equal((await listed.json()).result.tools.length,15);
 assert.equal((await tool("/mcp",tokens.access_token,"tools/list",{})).status,401);
 assert.equal((await tool("/mcp/journal",tokens.id_token,"tools/list",{})).status,401);
 assert.equal((await tool("/mcp/journal",tokens.access_token.slice(0,-3)+"bad","tools/list",{})).status,401);
 // Separate local disposable fixture. Explicit mapping into test-only
 // allowlist; never link to an actual production user or use a real key.
 const user=await db.prepare('SELECT id FROM "user" WHERE email=?').bind(account.email).first();
 await db.prepare("INSERT INTO awg_identity_map (better_auth_id,actor) VALUES (?,?)").bind(user.id,actor).run();
 const state=await get("/api/personal",cookie);assert.equal(state.status,200,await state.clone().text());const st=await state.json();assert.equal(st.testMode,true);
 const enable=await post("/api/personal",{action:"accept_collection",policyVersion:st.policyVersion,adultSelf:true,usResident:false},cookie);assert.equal(enable.status,200,await enable.clone().text());
 const grant=await post("/api/personal",{action:"set_assistant",policyVersion:st.policyVersion,read:true,write:true,acknowledged:true},cookie);assert.equal(grant.status,200,await grant.clone().text());
 const params={name:"log_my_personal_record",arguments:{kind:"journal",at:"2026-12-30T00:00:00Z",text:"FICTIONAL AWG MCP fixture",idempotencyKey:crypto.randomUUID()}};
 const write=await tool("/mcp/journal",tokens.access_token,"tools/call",params);assert.equal(write.status,200,await write.clone().text());let w=await write.json();assert.notEqual(w.result.isError,true,JSON.stringify(w));
 const readback=await tool("/mcp/journal",tokens.access_token,"tools/call",{name:"get_my_personal_records",arguments:{}});assert.equal(readback.status,200);let r=await readback.json();assert.match(r.result.content[0].text,/FICTIONAL AWG MCP fixture/);
 const primary=await mf.getD1Database("AWG_DB","awg");
 const stored=await primary.prepare("SELECT kind, resource_json, request_hash FROM personal_records").first();assert.equal(stored.kind,"encrypted");assert.doesNotMatch(stored.resource_json,/FICTIONAL AWG MCP fixture/);assert.equal(JSON.parse(stored.resource_json).schema,"awg-personal-a256gcm-v1");assert.equal(stored.request_hash.length,43);
 assert.equal((await primary.prepare("SELECT COUNT(*) n FROM personal_journal_keys").first()).n,1);
 const revoke=await post("/api/personal",{action:"set_assistant",policyVersion:st.policyVersion,read:false,write:false},cookie);assert.equal(revoke.status,200,await revoke.clone().text());
 const denied=await tool("/mcp/journal",tokens.access_token,"tools/call",{name:"get_my_personal_records",arguments:{}});assert.equal((await denied.json()).result.isError,true);
 const deletion=await post("/api/personal",{action:"delete",confirm:"DELETE PERSONAL JOURNAL"},cookie);assert.equal(deletion.status,200,await deletion.clone().text());
 for(const table of ["personal_records","personal_journals","personal_journal_keys","personal_assistant_grants"])assert.equal((await primary.prepare("SELECT COUNT(*) n FROM "+table).first()).n,0,table);
 console.log("PASS: combined Rust/auth Worker D1 bindings, cookie verification, preferences, hostile origin, full MCP PKCE, encrypted fictional read/write, revocation and deletion; real collection off");
}finally{await mf.dispose()}
