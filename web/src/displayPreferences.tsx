import {createContext,useContext,useEffect,useState,type ReactNode} from 'react';
import {useAuth} from './auth-client';
import {validTimezone,type Preferences} from './displayUnits';
export * from './displayUnits';
const defaults:Preferences={unitSystem:'imperial',timezone:'UTC'};
const Context=createContext(defaults);
export const useDisplayPreferences=()=>useContext(Context);
export function DisplayPreferencesProvider({children}:{children:ReactNode}){
 const {isSignedIn}=useAuth(),[p,setP]=useState(defaults),[draft,setDraft]=useState(defaults),[busy,setBusy]=useState(false),[error,setError]=useState(''),[saved,setSaved]=useState(false);
 useEffect(()=>{let active=true;setP(defaults);setDraft(defaults);setSaved(false);if(isSignedIn){void (async()=>{try{if(!isSignedIn)throw Error();const r=await fetch('/api/preferences',{credentials:'same-origin',cache:'no-store'});if(!r.ok)throw Error();const v=await r.json();const next:Preferences={unitSystem:v.unitSystem,timezone:v.saved===false?Intl.DateTimeFormat().resolvedOptions().timeZone:v.timezone};if(active){setP(next);setDraft(next);setSaved(v.saved!==false)}}catch{if(active)setError('Could not load saved preferences')}})()}return()=>{active=false}},[isSignedIn]);
 async function save(){setBusy(true);setError('');try{if(!validTimezone(draft.timezone))throw Error('Choose a valid IANA timezone');if(!isSignedIn)throw Error('Sign in required');const r=await fetch('/api/preferences',{method:'POST',credentials:'same-origin',headers:{'Content-Type':'application/json'},body:JSON.stringify(draft)});if(!r.ok)throw Error('Could not save preferences');setP(draft);setSaved(true)}catch(e){setError(e instanceof Error?e.message:'Could not save preferences')}finally{setBusy(false)}}
 const zones=typeof Intl.supportedValuesOf==='function'?Intl.supportedValuesOf('timeZone'):[];
 return <Context.Provider value={p}><article className="card" id="display-preferences"><h3>Display preferences</h3><p>These account settings change display and entry defaults, never historical observations.</p><label>Measurement system <select value={draft.unitSystem} onChange={e=>setDraft({...draft,unitSystem:e.target.value as Preferences['unitSystem']})}><option value="imperial">Imperial (US)</option><option value="metric">Metric</option></select></label><label>Timezone <input list="awg-timezones" value={draft.timezone} onChange={e=>setDraft({...draft,timezone:e.target.value})}/><datalist id="awg-timezones">{['UTC',...zones].map(z=><option key={z} value={z}/>)}</datalist></label><button className="button" disabled={busy} onClick={()=>void save()}>Save preferences</button>{error?<p role="alert">{error}</p>:saved?<small>Saved to your account</small>:<small>Device timezone shown until you save.</small>}</article>{children}</Context.Provider>;
}
