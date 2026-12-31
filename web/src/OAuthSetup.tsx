import {useEffect,useState,type FormEvent} from "react";
import {authClient} from "./auth-client";
import {validTimezone,type Preferences} from "./displayUnits";
type Setup={mode:'fictional'|'personal-fixture'|'personal';blocked:boolean;collection:boolean;sharing:boolean;read?:boolean;write?:boolean;policyVersion:string;preferences:Preferences&{saved?:boolean};ready:boolean};
async function api(path:string,body?:Record<string,unknown>){
 const response=await fetch(path,{credentials:"same-origin",cache:"no-store",method:body?"POST":"GET",headers:body?{"Content-Type":"application/json"}:undefined,body:body?JSON.stringify(body):undefined});
 if(!response.ok)throw Error("Unable to save your choice. Please sign in and try again.");
 return response.json();
}
export default function OAuthSetup(){
 const [status,setStatus]=useState<Setup|null>(null),[error,setError]=useState(""),[busy,setBusy]=useState(false);
 const [collection,setCollection]=useState(false),[sharing,setSharing]=useState(false),[read,setRead]=useState(false),[write,setWrite]=useState(false);
 const [pref,setPref]=useState<Preferences>({unitSystem:"imperial",timezone:Intl.DateTimeFormat().resolvedOptions().timeZone});
 useEffect(()=>{let active=true;void api("/api/assistant-onboarding").then((s:Setup)=>{if(active){setStatus(s);if(s.preferences.saved!==false)setPref(s.preferences);setRead(s.read??false);setWrite(s.write??false)}}).catch(()=>{if(active)setError("Please sign in again to review your choices.")});return()=>{active=false}},[]);
 const personal=status?.mode!=="fictional";const real=status?.mode==="personal";
 const canProceed=!!status&&!status.blocked&&collection&&sharing&&validTimezone(pref.timezone)&&(!personal||read||write)&&!busy;
 async function finish(ev:FormEvent){ev.preventDefault();if(!status||!canProceed)return;setBusy(true);setError("");try{
  // Each choice is a distinct, explicit action; no silent defaults for health data.
  await api("/api/preferences",pref);
  if(personal){
   if(!status.collection)await api("/api/personal",{action:"accept_collection",policyVersion:status.policyVersion,adultSelf:true,usResident:real});
   await api("/api/personal",{action:"set_assistant",read,write,acknowledged:true,policyVersion:status.policyVersion});
  }else{
   if(!status.collection)await api("/api/pilot",{action:"set_consent",choice:"collection",state:"accepted",version:status.policyVersion});
   if(!status.sharing)await api("/api/pilot",{action:"set_consent",choice:"sharing",state:"accepted",version:status.policyVersion});
  }
  const confirmed:Setup=await api("/api/assistant-onboarding");if(!confirmed.ready)throw Error("Privacy choices must be confirmed before you connect.");
  const r=await authClient.oauth2.consent({accept:true});if(r.error)throw Error("Connection was not approved. Try again.");
 }catch(e){setError(e instanceof Error?e.message:"Setup could not be completed.");setBusy(false)}}
 async function decline(){setBusy(true);try{const r=await authClient.oauth2.consent({accept:false});if(r.error)throw Error()}catch{setError("Connection declined. You can close this page.");setBusy(false)}}
 const zones=typeof Intl.supportedValuesOf==='function'?Intl.supportedValuesOf('timeZone'):[];
 return <><h1>Connect ChatGPT to AWG</h1><p className="auth-intro">Review your choices before connecting. Nothing is shared by default.</p>{status&&status.blocked?<p role="alert">This journal is unavailable. Connecting will not restore a deleted journal.</p>:status?<form className="oauth-setup" onSubmit={finish}>
 <fieldset><legend><span>1</span> Collection</legend><p>{real?"AWG stores the health entries you choose to log, their dates, account access and permissions. You can withdraw collection or delete the journal.":"This is a fictional-data preview; only fixed fabricated records may be stored."} Review the <a href={personal?"/personal-privacy":"/consumer-health-privacy"} target="_blank" rel="noreferrer">privacy notice</a>.</p><label className="choice"><input type="checkbox" checked={collection} onChange={e=>setCollection(e.target.checked)}/><span>{real?"I am 18 or older, live in the U.S., and consent to AWG storing my own journal entries.":"I agree to the described fictional-only collection."}{status.collection&&<small> You previously approved collection.</small>}</span></label></fieldset>
 <fieldset><legend><span>2</span> Assistant access</legend><p>{real?"OpenAI (ChatGPT) may receive the journal records you ask it to access, to retrieve or log your observations. OpenAI is a separate service and may retain copies or use them according to your settings. Turn off model improvement before sharing and review memory and retention. Revocation stops future access, not copies already received.":"Only fictional entries may be shared. Real health information is not available."} Read the <a href="https://openai.com/policies/privacy-policy/" target="_blank" rel="noreferrer">OpenAI privacy policy</a> and <a href="https://help.openai.com/en/articles/7730893-data-controls-in-chatgpt" target="_blank" rel="noreferrer">ChatGPT data controls</a>.</p><label className="choice"><input type="checkbox" checked={sharing} onChange={e=>setSharing(e.target.checked)}/><span>I separately agree to the described assistant sharing.</span></label>{personal&&<><label className="choice"><input type="checkbox" checked={read} onChange={e=>setRead(e.target.checked)}/>Allow reading my requested records</label><label className="choice"><input type="checkbox" checked={write} onChange={e=>setWrite(e.target.checked)}/>Allow logging entries I request</label></>}{!personal&&<small>You can still review the individual fictional-workspace grant in your dashboard.</small>}</fieldset>
 <fieldset><legend><span>3</span> Display preferences</legend><label>Measurement system<select value={pref.unitSystem} onChange={e=>setPref({...pref,unitSystem:e.target.value as Preferences["unitSystem"]})}><option value="imperial">Imperial (US)</option><option value="metric">Metric</option></select></label><label>Timezone<input list="oauth-zones" value={pref.timezone} onChange={e=>setPref({...pref,timezone:e.target.value})}/><datalist id="oauth-zones">{["UTC",...zones].map(z=><option value={z} key={z}/>)}</datalist></label><small>These preferences change display, not past records.</small></fieldset>
 <button className="button primary auth-submit" disabled={!canProceed}>{busy?"Saving your choices…":"Save choices and connect"}</button></form>:!error?<p role="status">Loading your privacy choices…</p>:null}
 <button className="text-button" type="button" onClick={()=>void decline()} disabled={busy}>Decline and cancel connection</button>{error&&<p role="alert" className="notice">{error}</p>}</>;
}
