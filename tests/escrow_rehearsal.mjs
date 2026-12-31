// Synthetic-only public test. Never supply or retrieve production keys.
// The recovery key is intentionally generated in RAM; only encrypted test
// escrow material is written to an OS-restricted temporary directory.
import assert from "node:assert/strict";
import {randomBytes,randomUUID,createHash,createHmac,createCipheriv,createDecipheriv} from "node:crypto";
import {mkdtempSync,writeFileSync,readFileSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
const schema="awg-personal-a256gcm-v1", version="fictional-drill-v1";
const b64=b=>Buffer.from(b).toString("base64url"), bytes=x=>Buffer.from(x,"base64url");
const aad=x=>Buffer.from(JSON.stringify(x));
const hmac=(k,msg)=>createHmac("sha256",k).update(msg).digest();
const seal=(k,context,p)=>{
 const n=randomBytes(12),c=createCipheriv("aes-256-gcm",k,n);
 c.setAAD(aad(context));
 return {nonce:b64(n),ct:b64(Buffer.concat([c.update(p),c.final(),c.getAuthTag()]))};
};
const open=(k,context,x)=>{
 const ct=bytes(x.ct),d=createDecipheriv("aes-256-gcm",k,bytes(x.nonce));
 d.setAAD(aad(context));d.setAuthTag(ct.subarray(-16));
 return Buffer.concat([d.update(ct.subarray(0,-16)),d.final()]);
};
const temp=mkdtempSync(join(tmpdir(),"awg-fictional-escrow-"));
const recoveryKey=randomBytes(32),kek=randomBytes(32);
const owner=createHash("sha256").update("awg-privacy-v1:personal-integration-fixture:user_hosted_escrow_fixture").digest("hex");
const journal=randomUUID(),id=randomUUID(),effective="2026-12-30T00:00:00Z";
const payload={id,resourceType:"Observation",status:"final",note:[{text:"FICTIONAL AWG escrow drill; not health data"}]};
const dek=randomBytes(32);
const wrapped={v:version,...seal(kek,["awg-personal-dek-wrap-v1",owner,journal,version],dek)};
const envelope={id,schema,...seal(dek,[schema,owner,journal,id,effective],aad(payload))};
const requestHash=b64(hmac(hmac(dek,"awg-personal-idempotency-key-v1"),aad(["awg-personal-idempotency-v1",owner,journal,id,payload])));
try {
 const escrowContext=["awg-escrow-rehearsal-v1",version];
 const escrow=seal(recoveryKey,escrowContext,kek);
 const file=join(temp,"encrypted-fictional-key.json");
 writeFileSync(file,JSON.stringify({version,...escrow}),{mode:0o600,flag:"wx"});
 kek.fill(0);dek.fill(0);
 const stored=JSON.parse(readFileSync(file,"utf8"));
 assert.throws(()=>open(randomBytes(32),escrowContext,stored));
 const corrupted={...stored,ct:b64(Buffer.concat([bytes(stored.ct).subarray(0,-1),Buffer.from([bytes(stored.ct).at(-1)^1])]))};
 assert.throws(()=>open(recoveryKey,escrowContext,corrupted));
 const recovered=open(recoveryKey,escrowContext,stored);
 const recoveredDek=open(recovered,["awg-personal-dek-wrap-v1",owner,journal,version],wrapped);
 const decoded=JSON.parse(open(recoveredDek,[schema,owner,journal,id,effective],envelope).toString());
 assert.deepEqual(decoded,payload);
 assert.throws(()=>open(recoveredDek,[schema,owner,"different-journal",id,effective],envelope));
 assert.throws(()=>open(recovered,["awg-personal-dek-wrap-v1","different-owner",journal,version],wrapped));
 recovered.fill(0);recoveredDek.fill(0);
 // Optional artifact contains ONLY the nonsecret fictional D1 fixture: ciphertext,
 // test record/owner IDs, and the wrapped DEK. No KEK, recovery key or plaintext.
 if(process.argv[2])writeFileSync(process.argv[2],JSON.stringify({owner,journal,id,effective,wrapped:JSON.stringify(wrapped),envelope:JSON.stringify(envelope),requestHash}),{mode:0o600,flag:"wx"});
 console.log("PASS: fictional key escrow restored exact encrypted record; wrong key, tampering, wrong owner and wrong context rejected.");
} finally { recoveryKey.fill(0);kek.fill(0);dek.fill(0);rmSync(temp,{recursive:true,force:true});}
