#!/usr/bin/env node
// Owner-only private terminal ceremony. This stages exactly one secret-only
// version; it NEVER deploys it or enables real records. No secret is printed.
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {readFile,mkdtemp,writeFile,rm,realpath} from 'node:fs/promises';
import {createInterface} from 'node:readline/promises';
import {tmpdir,homedir} from 'node:os';
import {dirname,join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {existsSync} from 'node:fs';
class SafeError extends Error {}
const fail=(message)=>{throw new SafeError(message)};
const args=process.argv.slice(2);
if(args.length!==2||!/^\w{32}$/.test(args[0])||!process.stdin.isTTY||!process.stdout.isTTY){console.error('Usage (owner in private terminal): node scripts/stage-production-key.mjs <Cloudflare account ID> <verified independent kit directory>');process.exit(1)}
const [account,requested]=args;
const repo=dirname(dirname(fileURLToPath(import.meta.url)));
const worker='awg-preview';
const wrangler=join(repo,'auth-worker/node_modules/.bin/wrangler');
const age=existsSync(join(homedir(),'.local/bin/age'))?join(homedir(),'.local/bin/age'):'age';
const token=process.env.CLOUDFLARE_API_TOKEN;
if(!token){console.error('Use a short-lived account-scoped Cloudflare API token (Workers Scripts edit and D1 query read), entered privately as an environment variable. Never send it in chat.');process.exit(1)}
const root='https://api.cloudflare.com/client/v4/accounts/'+account;
async function api(path,body){const r=await fetch(root+path,{method:body?'POST':'GET',headers:{Authorization:'Bearer '+token,...(body?{'Content-Type':'application/json'}:{})},...(body?{body:JSON.stringify(body)}:{})});const data=await r.json();if(!r.ok||!data.success)fail('Cloudflare preflight failed; verify account and permissions. No secret staged.');return data.result}
async function preflight(){const path='/workers/scripts/'+worker;const [deploy,versions,settings]=await Promise.all([api(path+'/deployments'),api(path+'/versions?per_page=1'),api(path+'/settings')]);const active=deploy.deployments?.[0]?.versions;const latest=versions.items?.[0]?.id;if(active?.length!==1||active[0].percentage!==100||active[0].version_id!==latest)fail('Latest Worker version is not the sole live version; stop for review.');const vars=settings.bindings??[];if(vars.some(v=>['AWG_PERSONAL_MODE','AWG_PERSONAL_MCP_MODE'].includes(v.name)&&v.text!=='disabled'))fail('Real-data gates must remain off.');const db=vars.find(v=>v.name==='AWG_DB'&&v.type==='d1')?.id;if(!db||!vars.some(v=>v.name==='AWG_PERSONAL_KEK_RING'&&v.type==='secret_text'))fail('Expected journal bindings missing.');const result=await api('/d1/database/'+db+'/query',{sql:'SELECT (SELECT COUNT(*) FROM personal_journals) journals,(SELECT COUNT(*) FROM personal_records) records,(SELECT COUNT(*) FROM personal_journal_keys) wrapped_keys'});const rows=result[0]?.results?.[0];if(!rows||['journals','records','wrapped_keys'].some(k=>rows[k]!==0))fail('Existing records or keys need a separately reviewed rotation.');return latest}
function capture(command,args,options={}){return new Promise((resolve,reject)=>{const child=spawn(command,args,{...options,stdio:['inherit','pipe','inherit']});let chunks=[],size=0;child.stdout.on('data',c=>{size+=c.length;if(size>4096){child.kill();reject(new Error('Unexpected recovery output'))}else chunks.push(c)});child.on('error',reject);child.on('close',code=>{if(code!==0)reject(new Error('Recovery verification did not complete'));else resolve(Buffer.concat(chunks))})})}
let dir,ring,configDir,rl;
try{
 dir=await realpath(requested);const staging=join(homedir(),'.awg-recovery');if(dir===staging||dir.startsWith(staging+'/')||dir===repo||dir.startsWith(repo+'/'))fail('Choose the independently stored recovery copy, not the local staging folder or repository.');
 if(!existsSync(wrangler))fail('Project-local Wrangler is missing.');
 const live=await preflight();console.log('Preflight OK: zero active personal records and wrapped keys; both gates off. Current version '+live);
 const meta=JSON.parse(await readFile(join(dir,'recovery-metadata.json'),'utf8'));
 ring=await capture(age,['-d',join(dir,'awg-production-ring.age')]);
 const parsed=JSON.parse(ring.toString('utf8'));const key=parsed?.keys?.[parsed.active];
 if(Object.keys(parsed).sort().join(',')!=='active,keys'||!/^prod-[A-Za-z0-9_-]{1,27}$/.test(parsed.active)||Object.keys(parsed.keys??{}).length!==1||!(/^[A-Za-z0-9_-]{43}$/).test(key??'')||Buffer.from(key,'base64url').length!==32||meta.version!==parsed.active||meta.fingerprint!==createHash('sha256').update(ring).digest('hex'))fail('Recovery kit failed validation.');
 console.log('RECOVERY VERIFIED: '+meta.version+' / '+meta.fingerprint);
 rl=createInterface({input:process.stdin,output:process.stdout});const answer=await rl.question('Confirm this independently stored kit is verified, its passphrase stored separately, and stage only the new key (type STAGE): ');rl.close();rl=null;if(answer!=='STAGE')fail('Cancelled; no secret staged.');
 if(await preflight()!==live)fail('Live version changed during review. Stop and recheck.');
 configDir=await mkdtemp(join(tmpdir(),'awg-key-stage-'));const config=join(configDir,'wrangler.json');await writeFile(config,JSON.stringify({name:worker,account_id:account,compatibility_date:'2026-12-30',send_metrics:false}),{mode:0o600});
 const child=spawn(wrangler,['versions','secret','put','AWG_PERSONAL_KEK_RING','--config',config,'--name',worker,'--message','Stage owner-verified production encryption key; real flags off','--tag',meta.version],{env:{...process.env,CLOUDFLARE_ACCOUNT_ID:account,WRANGLER_HIDE_BANNER:'true',WRANGLER_LOG:'log',WRANGLER_WRITE_LOGS:'false',WRANGLER_LOG_SANITIZE:'true',WRANGLER_SEND_METRICS:'false'},stdio:['pipe','pipe','pipe']});let output='';child.stdout.on('data',b=>{output+=b.toString();if(output.length>20000)child.kill()});child.stderr.resume();child.stdin.on('error',()=>{});child.stdin.end(ring);const status=await new Promise((resolve,reject)=>{child.on('error',reject);child.on('close',resolve)});ring.fill(0);ring=null;
 const id=output.match(/Created version ([a-f0-9-]{36})/i)?.[1];output='';if(status!==0||!id)fail('Draft staging result uncertain. Do not retry or deploy until the version list is reviewed.');console.log('DRAFT VERSION CREATED: '+id+' — do not deploy yet. Share only this version ID.');
}catch(e){console.error(e instanceof SafeError?e.message:'Recovery or staging failed safely. Review current Worker versions before retrying; no deployment attempted.');process.exitCode=1}finally{if(rl)rl.close();if(ring)ring.fill(0);if(configDir)await rm(configDir,{recursive:true,force:true})}
