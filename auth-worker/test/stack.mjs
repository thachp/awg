import {Miniflare,convertV4MiniflareOptions} from "miniflare";
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
const origin="https://awg.dev";
const mf=new Miniflare(convertV4MiniflareOptions({rootPath:"/tmp/awg-auth-stack",workers:[
{name:"awg",modules:[{type:"ESModule",path:"awg/index.js"},{type:"CompiledWasm",path:"awg/index_bg.wasm"}],compatibilityDate:"2026-12-30",d1Databases:{AWG_DB:"local-awesome-fictional-db",AWG_PRIVACY:"local-private-ledger"},serviceBindings:{AWG_AUTH:"auth",AWG_AUTH_VERIFY:{name:"auth",entrypoint:"VerifyIdentity"}},ratelimits:{AWG_RATE:{namespace_id:"42",simple:{limit:120,period:60}}}},
{name:"auth",modules:true,scriptPath:"auth/worker.js",compatibilityDate:"2026-12-30",compatibilityFlags:["nodejs_compat"],d1Databases:{AUTH_DB:"local-auth-db"},bindings:{AUTH_ORIGIN:origin,BETTER_AUTH_SECRET:"fictional-stack-test-secret-at-least-32-bytes-only",AUTH_ALLOW_NEW_ACCOUNTS:"true",AUTH_FROM:"auth@example.invalid"},email:{send_email:[{name:"AUTH_EMAIL",allowed_destination_addresses:["fixture@example.invalid"],allowed_sender_addresses:["auth@example.invalid"]}]}}
]}));
try{
 for(const [binding,worker,sql] of [["AWG_DB","awg","primary"],["AWG_PRIVACY","awg","ledger"],["AUTH_DB","auth","auth"]]){
  const db=await mf.getD1Database(binding,worker); const arr=JSON.parse(await readFile("/tmp/awg-auth-stack/"+sql+".json","utf8"));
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
 const consent=await post("/api/auth/oauth2/consent",{accept:true,oauth_query:loc.search.slice(1)},cookie);assert.equal(consent.status,200,await consent.clone().text());
 const callback=new URL((await consent.json()).url);assert.equal(callback.origin,"https://chatgpt.com");const code=callback.searchParams.get("code");assert.ok(code);
 const exchange=await mf.dispatchFetch(origin+"/api/auth/oauth2/token",{method:"POST",headers:{"content-type":"application/x-www-form-urlencoded"},body:new URLSearchParams({grant_type:"authorization_code",client_id:client,code,code_verifier:verifier,redirect_uri:cb,resource:origin+"/mcp/journal"})});
 assert.equal(exchange.status,200,await exchange.clone().text());const tokens=await exchange.json();
 const tool=(path,token,method,params)=>mf.dispatchFetch(origin+path,{method:"POST",headers:{"content-type":"application/json",authorization:"Bearer "+token},body:JSON.stringify({jsonrpc:"2.0",id:1,method,params})});
 const listed=await tool("/mcp/journal",tokens.access_token,"tools/list",{});assert.equal(listed.status,200,await listed.clone().text());assert.equal((await listed.json()).result.tools.length,15);
 assert.equal((await tool("/mcp",tokens.access_token,"tools/list",{})).status,401);
 assert.equal((await tool("/mcp/journal",tokens.id_token,"tools/list",{})).status,401);
 assert.equal((await tool("/mcp/journal",tokens.access_token.slice(0,-3)+"bad","tools/list",{})).status,401);
 console.log("PASS: combined Rust/auth Worker D1 bindings, cookie verification, preferences, hostile origin, full MCP PKCE and resource isolation, real-data gate");
}finally{await mf.dispose()}
