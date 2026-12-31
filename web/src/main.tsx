import { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import {useAuth} from './auth-client';
import AuthPage, {AuthControls} from './AuthPages';
import './styles.css';
import {DisplayPreferencesProvider,useDisplayPreferences,displayDate,displayMeasurement,formatMeasurement,type Preferences} from './displayPreferences';
import PersonalJournal from './PersonalJournal';
import AuthorizedUsers,{rememberCaregiverInvite} from './AuthorizedUsers';
import type {SettingsPanel} from './Modal';

type View = 'all' | 'pain' | 'bp';
type Quantity = { value: number; unit: string };
type DemoObservation = {
  resourceType: 'Observation';
  id: string;
  effectiveDateTime: string;
  valueQuantity?: Quantity;
  bodySite?: { text: string };
  component?: Array<{ valueQuantity: Quantity }>;
};
type DemoCondition = {
  resourceType: 'Condition'; id: string; code: { text: string };
  verificationStatus: { coding: Array<{ code: string }> };
};
type DemoRecord = DemoObservation | DemoCondition | { resourceType: 'Patient'; id: string };
type Bundle = { resourceType: 'Bundle'; entry: Array<{ resource: DemoRecord }> };

function BarChart({ values, max, label }: {values: number[]; max: number; label: string}) {
  return <div className="chart"><svg viewBox="0 0 240 54" role="img" aria-label={label + ': ' + values.join(', ')}>
    {values.map((value, index) => {
      const h = Math.max(3, Math.min(54, value / max * 54));
      return <rect key={index} x={index * 39} y={54 - h} width="25" height={h} rx="4"><title>{value}</title></rect>;
    })}
  </svg></div>;
}

function Row({ title, detail, status }: { title: string; detail: string; status: string }) {
  return <div className="row"><div><strong>{title}</strong><small>{detail}</small></div><span className="status">{status}</span></div>;
}

function SessionStatus() {
 const {isSignedIn}=useAuth(); const [status,setStatus]=useState('checking');
 useEffect(()=>{if(isSignedIn)void fetch('/api/session',{credentials:'same-origin',cache:'no-store'}).then(r=>setStatus(r.ok?'verified':'unverified')).catch(()=>setStatus('unverified'))},[isSignedIn]);
 return <span className="badge" role="status">Session {status}</span>;
}
type TestRecord = {id:string;meta?:{versionId?:string}; resourceType:string;effectiveDateTime?:string;recordedDate?:string; code?:{text?:string;coding?:Array<{display?:string;code:string}>}; valueQuantity?:Quantity;valueString?:string;component?:Array<{valueQuantity:Quantity}>;medicationCodeableConcept?:{text:string};status?:string;verificationStatus?:{coding:Array<{code:string}>}};
type ImportBatch = {batch_id:string;status:string;requester_client_id:string;inserted_count:number;approval_mode?:string;variant?:string;candidates:Array<{row:number;record:TestRecord;duplicate:boolean}>;flagged:Array<{row:number;reason:string}>};
type Pilot = { profile: boolean; privacyConsent?:{collection:string;sharing:string;requiredVersion:string}; deletionPending?:boolean; requestedAt?:string; activePurgedAt?:string|null; backupExpiryNotBefore?:string|null; records?: TestRecord[]; audit?: Array<{at:string; source:string; operation:string; outcome:string}>; clients?: Array<{client_id:string;can_read:number;can_record:number;can_export:number;can_revise:number;can_import:number;approved_at:string|null;revoked_at:string|null}>;imports?:ImportBatch[];autoImport?:boolean;report?:TestReport;trackerPreferences?:Array<{tracker:string;visible:number}>;accountRef?:string;shared?:Array<{patientId:string}>;caregivers?:{grants:Array<{recipient:string;revoked_at:string|null}>;invites:Array<{recipient:string;status:string;expires_at:string}>};voided?:Array<{resource_id:string;version:number;resource_type:string;effective_at:string}> };
type Point = {at:string;value:number;unit:string};
type TestReport = {recordCount:number;range:{first:string|null;last:string|null};metrics:Array<{key:string;label:string;points:Point[];count:number;latest:Point|null}>;bloodPressure:{count:number;latest:{at:string;systolic:number;diastolic:number}|null;points:Array<{at:string;systolic:number;diastolic:number}>};conditions:Array<{name:string;verification:string;recordedAt:string}>;medications:{regimens:number;taken:number;missed:number};timeline:TestRecord[];limitations:string[]};
const trackerOptions=[['pain','Pain'],['bp','Blood pressure'],['weight','Weight'],['height','Height'],['heart_rate','Heart rate'],['temperature','Temperature'],['oxygen_saturation','Oxygen saturation'],['blood_glucose','Blood glucose'],['symptoms','Other symptoms'],['medications','Medications'],['conditions','Conditions'],['daily','Daily events']];
function TrendChart({values,label}:{values:number[];label:string}) {
 const min=Math.min(...values),max=Math.max(...values),span=max-min||1;
 const points=values.map((value,i)=>[values.length===1?120:10+i/(values.length-1)*220,70-(value-min)/span*60]);
 return <svg className="trendchart" viewBox="0 0 240 80" role="img" aria-label={label+': '+values.join(', ')}><polyline points={points.map(p=>p.join(',')).join(' ')} fill="none" stroke="#36735c" strokeWidth="2.5"/>{points.map(([x,y],i)=><circle key={i} cx={x} cy={y} r="3" fill="#36735c"><title>{values[i]}</title></circle>)}</svg>;
}
function PrivateInsights({pilot,busy,request}:{pilot:Pilot;busy:boolean;request:(v:Record<string,string|boolean|number>)=>Promise<void>}){
 const [showReport,setShowReport]=useState(false);
 const prefs=useDisplayPreferences();
 const report=pilot.report;if(!report)return null;
 const visible=(key:string)=>pilot.trackerPreferences?.find(p=>p.tracker===key)?.visible!==0;
 const date=(s:string|null)=>s?displayDate(s,prefs):'Not recorded';
 return <section id="private-insights"><div className="toolbar"><h2>Your tracking overview</h2><button className="button" onClick={()=>setShowReport(!showReport)}>{showReport?'Hide care report':'View care report'}</button></div>
 <p className="preview-note">Based on your recorded fictional entries. No diagnosis or clinical interpretation.</p>
 <details><summary>Customize trackers</summary><div className="tracker-grid">{trackerOptions.map(([key,label])=><label key={key}><input type="checkbox" checked={visible(key)} disabled={busy} onChange={e=>void request({action:'set_tracker',tracker:key,visible:e.target.checked})}/> {label}</label>)}</div></details>
 <div className="cards insight-cards">{report.metrics.filter(m=>visible(m.key)&&m.count>0).map(m=><article className="card" key={m.key}><p>{m.label}</p><h3>{m.latest?formatMeasurement(m.latest.value,m.latest.unit,prefs):''}</h3><small>{m.count} recorded values</small><TrendChart values={m.points.map(p=>displayMeasurement(p.value,p.unit,prefs).value)} label={m.label}/></article>)}
 {visible('bp')&&report.bloodPressure.latest&&<article className="card"><p>Blood pressure</p><h3>{report.bloodPressure.latest.systolic}/{report.bloodPressure.latest.diastolic}</h3><small>mmHg · {report.bloodPressure.count} measurements</small><TrendChart values={report.bloodPressure.points.map(p=>p.systolic)} label="Systolic blood pressure"/></article>}
 {visible('medications')&&<article className="card"><p>Medication events</p><h3>{report.medications.taken} taken</h3><small>{report.medications.missed} missed · {report.medications.regimens} schedules</small><p className="preview-note">Only explicitly recorded events.</p></article>}
 {visible('conditions')&&<article className="card"><p>Condition records</p><h3>{report.conditions.length}</h3>{report.conditions.map((c,i)=><p key={i}>{c.name} · {c.verification}</p>)}</article>}
 {visible('symptoms')&&<article className="card"><p>Other symptoms</p><h3>{report.timeline.filter(r=>['Nausea','Fatigue'].includes(r.code?.text??'')).length}</h3><small>Recorded fictional entries</small></article>}
 {visible('daily')&&<article className="card"><p>Daily events</p><h3>{report.timeline.filter(r=>['Meal','Fluid intake','Urination','Bowel movement','Menstrual cycle'].includes(r.code?.text??'')).length}</h3><small>Recorded fictional entries</small></article>}
 </div>
 {showReport&&<article id="private-report" className="report-card"><div className="toolbar"><h2>Care report · fictional preview</h2><button className="button" onClick={()=>window.print()}>Print / Save PDF</button></div><p>{report.recordCount} records · {date(report.range.first)} to {date(report.range.last)}</p><h3>Recorded measurements</h3>{report.metrics.filter(m=>m.count>0).map(m=><Row key={m.key} title={m.label} detail={m.count+' recorded values'} status={m.latest?formatMeasurement(m.latest.value,m.latest.unit,prefs):''}/>)}{report.bloodPressure.latest&&<Row title="Blood pressure" detail={report.bloodPressure.count+' measurements'} status={report.bloodPressure.latest.systolic+'/'+report.bloodPressure.latest.diastolic+' mmHg'}/>}<h3>Conditions</h3>{report.conditions.map((c,i)=><Row key={i} title={c.name} detail={c.recordedAt} status={c.verification}/>)}<h3>Medication events</h3><p>{report.medications.regimens} schedules · {report.medications.taken} taken · {report.medications.missed} missed</p><h3>Full included timeline</h3>{report.timeline.map(r=><Row key={r.id} {...describeRecord(r,prefs)}/>)}<h3>Limitations</h3><ul>{report.limitations.map(l=><li key={l}>{l}</li>)}</ul></article>}
 </section>;
}
const sampleOptions = [
 ['pain','Pain'],['nausea','Nausea'],['fatigue','Fatigue'],['bp','Blood pressure'],['weight','Weight'],['height','Height'],['heart_rate','Heart rate'],['temperature','Temperature'],['oxygen_saturation','Oxygen saturation'],['blood_glucose','Blood glucose'],['condition_suspected','Suspected condition'],['condition_confirmed','Confirmed condition (example)'],['medication_regimen','Medication schedule'],['medication_taken','Medication taken'],['medication_missed','Medication missed'],['meal','Meal'],['fluid','Fluid intake'],['urine','Urination'],['bowel_movement','Bowel movement'],['cycle','Menstrual cycle']
];
function describeRecord(r:TestRecord,prefs:Preferences) {
 const title=r.code?.text??r.code?.coding?.[0]?.display??(r.component?'Blood pressure':r.medicationCodeableConcept?.text??r.resourceType);
 const value=r.valueQuantity?formatMeasurement(r.valueQuantity.value,r.valueQuantity.unit,prefs):r.component?r.component.map(c=>c.valueQuantity.value).join('/')+' mmHg':r.valueString??r.verificationStatus?.coding[0]?.code??r.status??'Sample';
 return {title,detail:displayDate(r.effectiveDateTime??r.recordedDate??'',prefs),status:value};
}
function PrivateWorkspace() {
  const prefs=useDisplayPreferences();
  const {isSignedIn}=useAuth();
  const [pilot,setPilot]=useState<Pilot>();
  const [kind,setKind]=useState('pain');
  const [variant,setVariant]=useState('basic');
  const [busy,setBusy]=useState(false);
  const [err,setErr]=useState('');
  const [recipient,setRecipient]=useState('');
  const [inviteCode,setInviteCode]=useState('');
  const [createdInvite,setCreatedInvite]=useState<{inviteCode:string;expiresAt:string}|null>(null);
  const [sharedRecords,setSharedRecords]=useState<TestRecord[]|null>(null);
  const [history,setHistory]=useState<{recordId:string;versions:Array<{record:TestRecord;operation:string;recordedAt:string;version:number}>}|null>(null);
  const [replacement,setReplacement]=useState('pain');
  const [deleteConfirmation,setDeleteConfirmation]=useState('');
  async function request(action?: Record<string,string|boolean|number>) {
    setBusy(true);setErr('');
    try {
      if(!isSignedIn)throw Error('Sign in first');
      const res=await fetch('/api/pilot',{method:action?'POST':'GET',credentials:'same-origin',headers:{...(action?{'Content-Type':'application/json'}:{})},body:action?JSON.stringify(action.action==='export_records'?{action:action.action}:action):undefined,cache:'no-store'});
      const body=await res.json();
      if(!res.ok)throw Error(typeof body.error==='string'?body.error:'Workspace unavailable');
      if(action?.action==='create_caregiver_invite'){setCreatedInvite(body);return}
      if(action?.action==='read_shared'){setSharedRecords(body.records??[]);return}
      if(action?.action==='record_history'){setHistory(body);return}
      if(action?.action==='privacy_access_report'){
        const url=URL.createObjectURL(new Blob([JSON.stringify(body,null,2)],{type:'application/json'}));const a=document.createElement('a');a.href=url;a.download='awg-fictional-privacy-access.json';a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);return;
      }
      if(action?.action==='export_records'){
        if(!body.synthetic||!body.bundle)throw Error(body.error??'Export unavailable');
        const format=String(action.exportFormat??'fhir'); // export format selected locally, never transmitted
        const raw=format==='csv'?body.csv:JSON.stringify(format==='history'?body.history:body.bundle,null,2);
        const url=URL.createObjectURL(new Blob([raw],{type:format==='csv'?'text/csv':'application/json'}));
        const a=document.createElement('a');a.href=url;a.download='awg-fictional-'+format+(format==='csv'?'.csv':'.json');a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);return;
      }
      setPilot(body);setSharedRecords(null);if(body.deletionPending){setHistory(null);setCreatedInvite(null);setDeleteConfirmation("");}
    }catch(e){setErr(e instanceof Error?e.message:'Workspace unavailable')}finally{setBusy(false)}
  }
  useEffect(()=>{if(isSignedIn)void request();},[isSignedIn]);
  if(!isSignedIn)return null;
  return <section id="private-workspace" className="connect-panel"><p className="eyebrow">PRIVATE TEST WORKSPACE</p><h2>Your own fictional records</h2><p>Try the account-specific workspace with fixed fictional samples. Do not enter real health information.</p>
   {err&&<p role="alert" className="error">{err}</p>}
   {pilot?.privacyConsent&&!pilot.deletionPending&&<article className="card"><h3>Privacy choices</h3><p><a href="/consumer-health-privacy">Consumer Health Data Privacy Policy</a> · This is a fictional-data test. Accepting these choices never authorizes actual health data.</p><div className="row"><div><strong>Collection</strong><small>Allow AWG to store fixed fictional log entries, account and preference information for your requested journal. Current choice: {pilot.privacyConsent.collection.replace('_',' ')}.</small></div><button className="button" disabled={busy} onClick={()=>void request({action:'set_consent',choice:'collection',state:'accepted',version:pilot.privacyConsent!.requiredVersion})}>Accept collection</button><button className="button" disabled={busy} onClick={()=>void request({action:'set_consent',choice:'collection',state:'withdrawn',version:pilot.privacyConsent!.requiredVersion})}>Withdraw</button></div><div className="row"><div><strong>Sharing (optional)</strong><small>Allow future, individually approved sharing of fictional journal entries with caregivers or AI assistants you choose. They may retain copies. Current choice: {pilot.privacyConsent.sharing.replace('_',' ')}.</small></div><button className="button" disabled={busy} onClick={()=>void request({action:'set_consent',choice:'sharing',state:'accepted',version:pilot.privacyConsent!.requiredVersion})}>Accept sharing</button><button className="button" disabled={busy} onClick={()=>void request({action:'set_consent',choice:'sharing',state:'withdrawn',version:pilot.privacyConsent!.requiredVersion})}>Withdraw</button></div>{pilot.profile&&<button className="button" disabled={busy} onClick={()=>void request({action:'privacy_access_report'})}>Download privacy access report</button>}<p>For other privacy requests or appeals, contact <a href="mailto:privacy@awg.dev">privacy@awg.dev</a>. Please do not send health details by email.</p></article>}
   {pilot&&!pilot.deletionPending&&<details><summary>Shared fictional workspaces</summary><p className="preview-note">Your test account reference: <code>{pilot.accountRef}</code>. Give this reference only to a test workspace owner who wants to invite you.</p><label>Invitation code <input value={inviteCode} onChange={e=>setInviteCode(e.target.value)} autoComplete="off" placeholder="Paste test invitation code"/></label><button className="button" disabled={busy||!inviteCode} onClick={()=>void request({action:'accept_caregiver_invite',code:inviteCode})}>Accept read-only test invite</button>{pilot.shared?.map((s,i)=><button className="button" key={s.patientId} disabled={busy} onClick={()=>void request({action:'read_shared',patientId:s.patientId})}>Open shared workspace {i+1}</button>)}{sharedRecords&&<div className="card"><button className="button" onClick={()=>setSharedRecords(null)}>Close shared view</button><h3>Shared fictional records · read only</h3>{sharedRecords.map(r=><Row key={r.id} {...describeRecord(r,prefs)}/>)}</div>}</details>}

   {!pilot?<button className="button" disabled={busy} onClick={()=>void request()}>Load workspace</button>:pilot.deletionPending?<div className="card"><h3>Deletion requested</h3><p>Workspace access and sharing are blocked. {pilot.activePurgedAt?"Active records have been purged.":"Active records have not yet been physically purged."} Backup expiry is tracked separately; deletion is not yet complete.</p><p>Requested: {pilot.requestedAt}</p>{pilot.activePurgedAt&&<p>Verified active purge: {pilot.activePurgedAt}</p>}{pilot.backupExpiryNotBefore&&<p>Backup expiry not before: {pilot.backupExpiryNotBefore}</p>}<button className="button" disabled={busy} onClick={()=>void request()}>Refresh status</button></div>:!pilot.profile?<button className="button primary" disabled={busy||pilot.privacyConsent?.collection!=='accepted'} onClick={()=>void request({action:'create_profile'})}>Create test workspace</button>:<>
    <PrivateInsights pilot={pilot} busy={busy} request={request}/><div className="actions"><label htmlFor="sample-type">Sample to add</label><select id="sample-type" value={kind} onChange={e=>setKind(e.target.value)}>{sampleOptions.map(([value,label])=><option value={value} key={value}>{label}</option>)}</select><button className="button primary" disabled={busy} onClick={()=>void request({action:'log_sample',kind,idempotencyKey:crypto.randomUUID()})}>Add fictional entry</button><button className="button" disabled={busy} onClick={()=>void request()}>Refresh workspace</button></div>
    <details><summary>Privacy and deletion</summary><p>Request deletion of this fictional workspace, including its records and sharing grants. Access will be blocked immediately; active storage purge and backup expiry are verified separately. This action cannot be undone from the dashboard.</p><label>Type DELETE TEST WORKSPACE to confirm <input autoComplete="off" value={deleteConfirmation} onChange={e=>setDeleteConfirmation(e.target.value)} /></label><button className="button" disabled={busy||deleteConfirmation!=="DELETE TEST WORKSPACE"} onClick={()=>void request({action:"request_deletion",confirm:deleteConfirmation})}>Request test workspace deletion</button></details>
    <div className="toolbar"><h3>Test records ({pilot.records?.length??0})</h3><button className="button" disabled={busy} onClick={()=>void request({action:'export_records',exportFormat:'fhir'})}>Export FHIR</button><button className="button" disabled={busy} onClick={()=>void request({action:'export_records',exportFormat:'csv'})}>Export CSV + versions</button><button className="button" disabled={busy} onClick={()=>void request({action:'export_records',exportFormat:'history'})}>Export history</button></div>
    {pilot.records?.length?pilot.records.map(r=><details className="record-detail" key={r.id}><summary><Row {...describeRecord(r,prefs)}/></summary><div className="actions"><small>Version {r.meta?.versionId??'1'}</small><button className="button" disabled={busy} onClick={()=>void request({action:'record_history',recordId:r.id})}>View history</button><select aria-label="Fictional replacement" value={replacement} onChange={e=>setReplacement(e.target.value)}>{sampleOptions.map(([v,label])=><option key={v} value={v}>{label}</option>)}</select><button className="button" disabled={busy} onClick={()=>void request({action:'correct_record',recordId:r.id,expectedVersion:Number(r.meta?.versionId??1),kind:replacement,idempotencyKey:crypto.randomUUID()})}>Correct with sample</button><button className="button" disabled={busy} onClick={()=>{if(window.confirm('Void this fictional entry? Its history will remain available.'))void request({action:'void_record',recordId:r.id,expectedVersion:Number(r.meta?.versionId??1),idempotencyKey:crypto.randomUUID()})}}>Void fictional entry</button></div></details>):<p>No sample records yet.</p>}
    {pilot.voided?.length?<details><summary>Voided entries ({pilot.voided.length})</summary>{pilot.voided.map(v=><Row key={v.resource_id} title={v.resource_type+' · voided'} detail={v.effective_at} status={'Version '+v.version}/>)}{pilot.voided.map(v=><button className="button" key={v.resource_id} disabled={busy} onClick={()=>void request({action:'record_history',recordId:v.resource_id})}>History of {v.resource_id.slice(0,8)}</button>)}</details>:null}
    {history&&<article className="card"><div className="toolbar"><h3>Immutable record history</h3><button className="button" onClick={()=>setHistory(null)}>Close</button></div>{history.versions.map(v=><div key={v.version}><p>Version {v.version} · {v.operation} · {v.recordedAt}</p><Row {...describeRecord(v.record,prefs)}/></div>)}</article>}
    <h3>Caregiver test access</h3><p>Invite a specific development account to view this fictional workspace. Invitations expire in 24 hours, are bound to the recipient's account reference, and never grant recording or assistant access.</p>
    <label>Recipient's test account reference <input autoComplete="off" value={recipient} onChange={e=>setRecipient(e.target.value)} placeholder="user_…"/></label><button className="button" disabled={busy||!recipient} onClick={()=>void request({action:'create_caregiver_invite',recipient})}>Generate read-only invitation</button>
    {createdInvite&&<div className="notice"><strong>Private invitation code</strong><p style={{overflowWrap:'anywhere'}}>{createdInvite.inviteCode}</p><p>Expires {createdInvite.expiresAt}. Share privately only with that account.</p><button className="button" onClick={()=>void navigator.clipboard.writeText(createdInvite.inviteCode)}>Copy code</button><button className="button" onClick={()=>{setCreatedInvite(null);void request()}}>Hide code</button></div>}
    {pilot.caregivers?.grants.map(g=><div className="row" key={g.recipient}><div><strong>{g.revoked_at?'Revoked':'Read-only caregiver'}</strong><small>{g.recipient}</small></div>{!g.revoked_at&&<button className="button" disabled={busy} onClick={()=>void request({action:'revoke_caregiver',recipient:g.recipient})}>Revoke</button>}</div>)}
    {pilot.caregivers?.invites.filter(i=>i.status==='pending').map((i,n)=><div className="row" key={n}><div><strong>Pending read-only invitation</strong><small>{i.recipient} · expires {i.expires_at}</small></div><button className="button" disabled={busy} onClick={()=>void request({action:'revoke_caregiver',recipient:i.recipient})}>Cancel invite</button></div>)}
    <h3>Historical import</h3><p>Try a built-in fictional journal. The preview flags incomplete rows and existing entries. Actual notes and uploads remain disabled.</p>
    <label className="row"><div><strong>Auto-import validated fictional records</strong><small>On by default for this fictional preview. Approved assistants can save valid sample rows without separate batch approval. Incomplete rows are excluded and existing records are skipped. Turn off anytime.</small></div><input type="checkbox" checked={pilot.autoImport??false} disabled={busy} onChange={e=>void request({action:'set_auto_import',enabled:e.target.checked})}/></label>
    <div className="actions"><label htmlFor="fixture">Example journal</label><select id="fixture" value={variant} onChange={e=>setVariant(e.target.value)}><option value="basic">Basic fictional history</option><option value="messy">Messy history (units, duplicates, conflicts)</option></select><button className="button" disabled={busy} onClick={()=>void request({action:'preview_import',batchId:crypto.randomUUID(),variant})}>Preview fictional journal</button><button className="button primary" disabled={busy||!pilot.autoImport} onClick={()=>void request({action:'auto_import',batchId:crypto.randomUUID(),variant})}>Auto-import fictional journal</button></div>
    {pilot.imports?.map(b=><article className="card" key={b.batch_id}><div className="toolbar"><strong>{b.variant==='messy'?'Messy fictional history':'Fictional historical journal'}</strong><span className="status">{b.status}{b.approval_mode==='auto'?' · auto-approved':''}</span></div><p>{b.requester_client_id?'Assistant requested':'Web requested'} · {b.candidates.length} candidates · {b.flagged.length} excluded</p>{b.candidates.map(c=><Row key={c.row} {...describeRecord(c.record,prefs)} status={c.duplicate?'Already exists':describeRecord(c.record,prefs).status}/>)}{b.flagged.map(f=><p className="preview-note" key={f.row}>Row {f.row}: {f.reason}</p>)}{(b.status==='pending'||(b.status==='approved'&&b.approval_mode==='auto'&&!pilot.autoImport))&&<div className="actions"><button className="button primary" disabled={busy} onClick={()=>void request({action:'approve_import',batchId:b.batch_id})}>Approve these valid rows</button><button className="button" disabled={busy} onClick={()=>void request({action:'reject_import',batchId:b.batch_id})}>Reject</button></div>}{b.status==='approved'&&(b.requester_client_id?<p>Approved. Ask your assistant to commit this batch.</p>:<button className="button primary" disabled={busy} onClick={()=>void request({action:'commit_import',batchId:b.batch_id})}>Commit approved rows</button>)}{b.status==='committed'&&<p>Imported {b.inserted_count} new records; existing records were skipped.</p>}</article>)}
    <h3>Connected assistants</h3><p>Connect using <strong>https://awg.dev/mcp</strong> with OAuth and call a private test tool to request access. Approve only clients you recognize. New approvals permit reading and logging fixed fictional samples. Choose additional permissions individually. An assistant may retain copies of data returned to it; revocation stops future access, not previously returned copies. Never connect real health data in this preview.</p>
    {pilot.clients?.length?pilot.clients.map(c=><div className="row" key={c.client_id}><div style={{overflowWrap:'anywhere'}}><strong>{c.revoked_at?'Revoked':c.approved_at?'Approved':'Awaiting approval'}</strong><small>{c.client_id}</small></div>{!c.revoked_at&&<button className="button" disabled={busy} onClick={()=>void request({action:c.approved_at?'revoke_client':'approve_client',clientId:c.client_id})}>{c.approved_at?'Revoke':'Approve read and logging'}</button>}{c.approved_at&&!c.revoked_at&&<div className="actions">{([['can_read','Read'],['can_record','Log'],['can_import','Import'],['can_revise','Correct/void'],['can_export','Export']] as const).map(([permission,label])=><label key={permission}><input type="checkbox" checked={!!c[permission]} disabled={busy} onChange={e=>void request({action:'set_client_permission',clientId:c.client_id,permission,allowed:e.target.checked})}/>{label}</label>)}</div>}</div>):<p>No assistant requests yet.</p>}
    <h3>Recent audit activity</h3>{pilot.audit?.map((a,i)=><Row key={i} title={a.operation} detail={a.at+' · '+a.source} status={a.outcome}/>)}
   </>}{busy&&<p className="preview-note" role="status">Working…</p>}
  </section>
}

function SignedInWorkspaces({panel,onPanelChange}:{panel:SettingsPanel|null;onPanelChange:(p:SettingsPanel|null)=>void}){ const [personalVisible,setPersonalVisible]=useState<boolean|null>(null); return <><PersonalJournal onAvailable={setPersonalVisible} panel={panel} onPanelChange={onPanelChange}/>{personalVisible===false&&<p className="notice">Personal journal collection is currently unavailable for this account.</p>}</> }

function App() {
  const {isSignedIn,isPending,user}=useAuth();
  const demo=window.location.pathname==='/demo';
  const [pendingInvite,setPendingInvite]=useState(()=>rememberCaregiverInvite());
  const [panel,setPanel]=useState<SettingsPanel|null>(()=>{const p=new URLSearchParams(window.location.search).get('settings');return pendingInvite?'caregivers':p==='display'||p==='privacy'||p==='data'||p==='export'||p==='history'||p==='delete'||p==='caregivers'?p:null});
  const [view, setView] = useState<View>('all');
  const [records, setRecords] = useState<DemoRecord[]>([]);
  const [error, setError] = useState(false);
  const [loading, setLoading] = useState(true);
  useEffect(() => {
    if(!demo)return;
    const abort = new AbortController();
    fetch('/api/demo/records', { signal: abort.signal, cache: 'no-store' })
      .then(res => { if (!res.ok) throw Error('Preview API unavailable'); return res.json() as Promise<Bundle>; })
      .then(bundle => {
        if (bundle.resourceType !== 'Bundle' || !Array.isArray(bundle.entry)) throw Error('Invalid sample bundle');
        setRecords(bundle.entry.map(entry => entry.resource));
        setLoading(false);
      })
      .catch(e => { if (!abort.signal.aborted) { console.error('Sample load failed', e); setError(true); setLoading(false); } });
    return () => abort.abort();
  }, [demo]);
  const conditions = records.filter((r): r is DemoCondition => r.resourceType === 'Condition');
  const obs = records.filter((r): r is DemoObservation => r.resourceType === 'Observation').sort((a,b) => a.effectiveDateTime.localeCompare(b.effectiveDateTime));
  const pain = obs.filter(r => r.valueQuantity !== undefined);
  const bp = obs.filter(r => r.component !== undefined);
  const latestPain = pain.at(-1)?.valueQuantity?.value;
  const latestBp = bp.at(-1)?.component?.map(c => c.valueQuantity.value).join('/');
  const filtered = obs.slice().reverse().filter(r => view === 'all' || (view === 'pain' && r.valueQuantity) || (view === 'bp' && r.component));
  if(!demo)return <>
    <header><a className="brand" href="/"><div className="logo" aria-hidden="true">a<span>.</span></div><div><strong>AWG</strong><small>Your wellness journal</small></div></a><nav aria-label="Primary navigation"><a href="#overview">Overview</a><a href="#conditions">Conditions</a><a href="#timeline">Timeline</a></nav><AuthControls onSettings={setPanel}/></header>
    <main><section><p className="eyebrow">YOUR HEALTH, IN CONTEXT</p><h1>Your personal wellness journal.</h1><p className="sub">Track your own health observations privately, at your own pace.</p></section>
    {isPending?<p role="status">Loading your journal…</p>:isSignedIn?<><DisplayPreferencesProvider key={user?.id} open={panel==='display'} onClose={()=>setPanel(null)}><SignedInWorkspaces panel={panel} onPanelChange={setPanel}/><AuthorizedUsers key={user?.id} open={panel==='caregivers'} onClose={()=>setPanel(null)} pendingInvite={pendingInvite} onInviteHandled={()=>{sessionStorage.removeItem('awg-pending-caregiver-invite');setPendingInvite('')}}/></DisplayPreferencesProvider></>:<article className="card"><h2>Start your journal</h2><p>{pendingInvite?'Sign in with the email address your caregiver invitation was sent to.':'Sign in or create an account, then review your privacy choices before adding entries.'}</p><div className="actions"><a className="button primary" href="/sign-in">Sign in</a><a className="button" href="/sign-up">Create account</a></div></article>}
    <footer>AWG · A Wellness Guide <span>© 2026 AWG</span><a href="/terms">Terms of Service</a><a href="/privacy">Privacy Policy</a><a href="/consumer-health-privacy">Consumer Health Data Privacy Policy</a><a href="/demo">Fictional demo</a></footer></main>
  </>;
  return <>
    <header><a className="brand" href="/"><div className="logo" aria-hidden="true">a<span>.</span></div><div><strong>AWG</strong><small>Your wellness journal</small></div></a><nav aria-label="Primary navigation"><a href="#overview">Overview</a><a href="#conditions">Conditions</a><a href="#timeline">Timeline</a></nav><AuthControls/></header>
    <main>
      <p className="notice"><strong>Fictional sample demo</strong> All example readings and conditions on this page are fabricated. <a href="/dashboard">Open your private journal</a> to record your own wellness observations.</p>
      <section id="overview"><p className="eyebrow">YOUR HEALTH, IN CONTEXT</p><h1>A sample day, one record at a time.</h1><p className="sub">A quiet, personal space to understand your symptoms, measurements and care over time.</p>
        <div className="toolbar"><h2>Health overview</h2><label htmlFor="view">Tracking view</label><select id="view" value={view} onChange={e => setView(e.target.value as View)}><option value="all">All conditions</option><option value="pain">Endometriosis</option><option value="bp">Hypertension</option></select></div>
        {error && <p role="alert" className="error">Unable to load the synthetic dataset. Please refresh.</p>}
        {loading && <p role="status" className="loading">Loading sample data…</p>}
        {!loading && !error && <div className="cards">
          {view !== 'bp' && <article className="card"><p>Recent pain</p><h3>{latestPain === undefined ? '—' : latestPain + ' / 10'}</h3><small>0–10 scale · latest example</small><BarChart values={pain.map(r => r.valueQuantity!.value)} max={10} label="Recent pain scores"/></article>}
          {view !== 'pain' && <article className="card"><p>Blood pressure</p><h3>{latestBp ?? '—'}</h3><small>mmHg · latest example</small><BarChart values={bp.map(r => r.component![0].valueQuantity.value)} max={160} label="Recent systolic readings"/></article>}
          <article className="card"><p>Conditions</p><h3>{conditions.length}</h3><small>Track confirmed and suspected separately.</small><div className="hint">A clearer picture for your next appointment.</div></article>
        </div>}
      </section>
      <section id="conditions"><h2>Conditions</h2><div className="list">{conditions.map(r => <Row key={r.id} title={r.code.text} detail="Fictional sample condition" status={r.verificationStatus.coding[0]?.code ?? 'Unspecified'}/>)}</div></section>
      <section id="timeline"><div className="toolbar"><h2>Health timeline</h2><a className="button" href="/api/demo/records">View sample FHIR</a></div><div className="list" aria-live="polite">{filtered.map(r => {
        const date = new Date(r.effectiveDateTime).toLocaleString('en-US',{timeZone:'America/Los_Angeles',dateStyle:'medium',timeStyle:'short'});
        const label = r.valueQuantity ? 'Pain · ' + (r.bodySite?.text ?? 'Location unknown') : 'Blood pressure';
        const value = r.valueQuantity ? r.valueQuantity.value + '/10' : r.component?.map(c => c.valueQuantity.value).join('/') + ' mmHg';
        return <Row key={r.id} title={label} detail={date} status={value}/>;
      })}</div></section>
      <footer>AWG · A Wellness Guide <span>© 2026 · Synthetic preview</span><a href="/terms">Terms of Service</a><a href="/privacy">Privacy Policy</a><a href="https://github.com/thachp/awg">Source</a></footer>
    </main>
  </>;
}
const container = document.getElementById('root');
if (container) createRoot(container).render(<StrictMode>{["/sign-in","/sign-up","/consent","/reset-password"].includes(window.location.pathname)?<AuthPage/>:<App/>}</StrictMode>);
