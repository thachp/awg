import {Miniflare,convertV4MiniflareOptions} from "miniflare";
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
const origin="https://awg.dev";
const mf=new Miniflare(convertV4MiniflareOptions({rootPath:process.env.AWG_AUTH_BUILD_DIR??"/tmp/awg-auth-dryrun",workers:[{name:"awg-auth-test",modules:true,scriptPath:"worker.js",compatibilityDate:"2026-12-30",compatibilityFlags:["nodejs_compat"],d1Databases:{AUTH_DB:"fictional-local-auth"},bindings:{AUTH_ORIGIN:origin,BETTER_AUTH_SECRET:"fictional-local-worker-test-secret-32-bytes-only",AUTH_ALLOW_NEW_ACCOUNTS:"true",AUTH_FROM:"auth@example.invalid"},email:{send_email:[{name:"AUTH_EMAIL",allowed_destination_addresses:["fixture@example.invalid"],allowed_sender_addresses:["auth@example.invalid"]}]}}]}));
try{
 const db=await mf.getD1Database("AUTH_DB");
 for(const p of ["migrations/0001_better_auth.sql","migrations/0002_identity_map.sql","migrations/0003_passkey.sql"]){let sql=(await readFile(p,"utf8")).replace(/^--.*$/gm,"");const statements=sql.split(";").map(s=>s.trim()).filter(Boolean);await db.batch(statements.map(s=>db.prepare(s)));}
 const meta=await mf.dispatchFetch(origin+"/.well-known/oauth-authorization-server/api/auth");
 assert.equal(meta.status,200,await meta.clone().text());assert.equal((await meta.json()).issuer,origin+"/api/auth");
 const no=await mf.dispatchFetch(origin+"/internal/verify");assert.equal(no.status,404);
 const payload={name:"Fictional User",email:"fixture@example.invalid",password:"fictional-password-1234"};
 const api=(path,body)=>mf.dispatchFetch(origin+path,{method:"POST",headers:{origin,"content-type":"application/json","cf-connecting-ip":"192.0.2.1"},body:JSON.stringify(body)});
 let signup=await api("/api/auth/sign-up/email",payload);assert.equal(signup.status,200,await signup.clone().text());
 let login=await api("/api/auth/sign-in/email",{email:payload.email,password:payload.password});assert.notEqual(login.status,200);
 // Node test covers the actual verification-email token. This local D1-specific
 // check seeds only its fabricated user's verified state to exercise cookie binding.
 const row=await db.prepare('SELECT id FROM "user" WHERE email=?').bind(payload.email).first();assert.match(row.id,/^ba_[a-f0-9]{32}$/);
 await db.prepare('UPDATE "user" SET emailVerified=1 WHERE id=?').bind(row.id).run();
 login=await api("/api/auth/sign-in/email",{email:payload.email,password:payload.password});assert.equal(login.status,200,await login.clone().text());
 const cookie=login.headers.getSetCookie().map(x=>x.split(";")[0]).join("; ");
 const identity=await mf.dispatchFetch(origin+"/internal/verify",{headers:{cookie}});assert.equal(identity.status,404,await identity.clone().text());
 const disallowed=await mf.dispatchFetch(origin+"/internal/verify",{headers:{"x-awg-resource":"/mcp/journal",cookie}});assert.equal(disallowed.status,404);
 console.log("PASS: local Cloudflare D1 metadata, unverified denial, verified login, inaccessible internal entrypoint");
}finally{await mf.dispose()}
