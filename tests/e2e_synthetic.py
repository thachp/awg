import pathlib,json,urllib.request,urllib.error,urllib.parse,uuid,base64,secrets,http.cookiejar,os,time

# Explicit opt-in: creates and deletes two temporary Clerk development identities.
# The synthetic-only database retains their isolated audit and voided record.
assert os.environ.get("AWG_RUN_LIVE_TESTS")=="1", "Set AWG_RUN_LIVE_TESTS=1 to run against the deployed synthetic preview."
env={k.strip():v.strip().strip('"').strip("'") for k,v in (l.split('=',1) for l in pathlib.Path('web/.env.local').read_text().splitlines() if '=' in l)}
key=env.get('CLERK_SECRET_KEY','');assert key.startswith('sk_test_')
ids=[]
def request(url,method='POST',headers=None,body=None,opener=None):
 req=urllib.request.Request(url,method=method,headers=headers or {},data=body)
 try:
  with (opener.open(req,timeout=15) if opener else urllib.request.urlopen(req,timeout=15)) as resp:
   return resp.status,json.load(resp)
 except urllib.error.HTTPError as e:
  try:data=json.load(e);codes=[i.get('code') for i in data.get('errors',[])];return e.code,{'codes':codes,'error':data.get('error'),'code':data.get('code')}
  except:return e.code,{'codes':['non_json']}
def clerk(path,method='POST',body=None):
 return request('https://api.clerk.com/v1'+path,method,{'Authorization':'Bearer '+key,'Content-Type':'application/json','Accept':'application/json','User-Agent':'AWG development test'},json.dumps(body or {}).encode() if method=='POST' else None)
def create_user():
 code,u=clerk('/users',body={'email_address':['awg-fixture-'+uuid.uuid4().hex[:12]+'+clerk_test@example.com'],'first_name':'Synthetic','last_name':'AWGTest','password':secrets.token_urlsafe(24)+'Aa1!','skip_legal_checks':True})
 assert code<300 and u.get('id'),(code,u)
 ids.append(u['id']);return u['id']
def get_jwt(uid):
 code,ticket=clerk('/sign_in_tokens',body={'user_id':uid,'expires_in_seconds':120})
 assert code<300 and ticket.get('token'),(code,ticket.get('codes'))
 opener=urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
 fapi='https://dashing-jaguar-4868.clerk.accounts.dev/v1'
 header={'Origin':'https://awg.dev','Referer':'https://awg.dev/','Content-Type':'application/x-www-form-urlencoded','Accept':'application/json','User-Agent':'AWG development test'}
 code,test_token=clerk('/testing_tokens',body={})
 test=test_token.get('token','') if code<300 else ''
 code,dev=request(fapi+'/dev_browser',headers=header,body=b'',opener=opener)
 if code>=300:raise RuntimeError(('dev browser',code,dev.get('codes')))
 browser=dev.get('token') or dev.get('jwt') or dev.get('response',{}).get('token')
 if not browser:raise RuntimeError(('dev browser keys only',list(dev.keys())))
 query='?'+urllib.parse.urlencode({'__clerk_testing_token':test,'__clerk_db_jwt':browser})
 code,res=request(fapi+'/client/sign_ins'+query,headers=header,body=urllib.parse.urlencode({'strategy':'ticket','ticket':ticket['token']}).encode(),opener=opener)
 if code>=300:raise RuntimeError(('FAPI sign-in',code,res.get('codes')))
 sign_in=res.get('response',{})
 sid=sign_in.get('created_session_id')
 if not sid:raise RuntimeError(('FAPI status',sign_in.get('status'),list(res.keys())))
 # Prefer token in the signed-in client session if present; otherwise use the FAPI token endpoint.
 jwt=None
 for s in res.get('client',{}).get('sessions',[]):
  if s.get('id')==sid:jwt=s.get('last_active_token',{}).get('jwt')
 if not jwt:
  code,t=request(fapi+'/client/sessions/'+sid+'/tokens'+query,headers=header,body=b'',opener=opener)
  if code>=300:raise RuntimeError(('FAPI token',code,t.get('codes')))
  jwt=t.get('jwt') or t.get('response',{}).get('jwt')
 if not jwt:raise RuntimeError('FAPI returned no token')
 p=jwt.split('.')[1];claims=json.loads(base64.urlsafe_b64decode(p+'='*((-len(p))%4)))
 print('Origin-bound fixture token:',claims.get('azp')=='https://awg.dev',flush=True)
 assert claims.get('azp')=='https://awg.dev'
 return jwt
def api(token,body=None,path='/api/pilot'):
 return request('https://awg.dev'+path,'POST' if body else 'GET',{'Authorization':'Bearer '+token,'Content-Type':'application/json','Origin':'https://awg.dev','User-Agent':'AWG development test'},json.dumps(body).encode() if body else None)
try:
 owner=create_user();caregiver=create_user();ot=get_jwt(owner);ct=get_jwt(caregiver)
 def call(token,body=None,path='/api/pilot',expected=200):
  c,b=api(token,body,path)
  assert c==expected,(body.get('action') if body else path,c,b.get('error') or b.get('code') or b.get('codes'))
  return b
 assert call(ot,path='/api/session')['authenticated']
 # A valid token may not be altered or accepted under another JWT algorithm.
 h,p,sig=ot.split('.')
 payload=json.loads(base64.urlsafe_b64decode(p+'='*((-len(p))%4)))
 payload['azp']='https://invalid.example'
 altered=base64.urlsafe_b64encode(json.dumps(payload,separators=(',',':')).encode()).decode().rstrip('=')
 bad_signature=('A' if sig[0]!='A' else 'B')+sig[1:]
 head=json.loads(base64.urlsafe_b64decode(h+'='*((-len(h))%4)));head['alg']='none'
 bad_header=base64.urlsafe_b64encode(json.dumps(head).encode()).decode().rstrip('=')
 for bad in [h+'.'+altered+'.'+sig,h+'.'+p+'.'+bad_signature,bad_header+'.'+p+'.'+sig]:
  assert api(bad,path='/api/session')[0]==401
 print('Tampered payload, signature and algorithm rejected',flush=True)
 assert call(ct,path='/api/session')['authenticated']
 call(ot,{'action':'create_profile'},expected=403)
 assert call(ot,{'action':'set_consent','choice':'collection','state':'accepted','version':'preview-2026-12-30'})['privacyConsent']['collection']=='accepted'
 assert call(ot,{'action':'create_profile'})['profile']
 call(ot,{'action':'create_caregiver_invite','recipient':caregiver},expected=403)
 assert call(ot,{'action':'set_consent','choice':'sharing','state':'accepted','version':'preview-2026-12-30'})['privacyConsent']['sharing']=='accepted'
 print('New workspace requires collection consent; sharing requires separate choice',flush=True)
 assert call(ct)['profile']==False
 key=str(uuid.uuid4())
 result=call(ot,{'action':'log_sample','kind':'pain','idempotencyKey':key})
 row=next(r for r in result['records'] if r['id']==key);patient=row['subject']['reference'].split('/')[1]
 assert row['meta']['versionId']=='1'
 print('Owner record created; caregiver starts without private workspace',flush=True)
 invite=call(ot,{'action':'create_caregiver_invite','recipient':caregiver});code=invite['inviteCode']
 assert invite['permission']=='read-only'
 call(ct,{'action':'read_shared','patientId':patient},expected=403)
 call(ot,{'action':'accept_caregiver_invite','code':code},expected=400)
 accepted=call(ct,{'action':'accept_caregiver_invite','code':code})
 assert any(x['patientId']==patient for x in accepted['shared'])
 shared=call(ct,{'action':'read_shared','patientId':patient})
 assert len(shared['records'])==1 and shared['records'][0]['id']==key
 call(ct,{'action':'log_sample','kind':'pain','idempotencyKey':str(uuid.uuid4())},expected=403)
 call(ct,{'action':'export_records'},expected=403)
 print('Recipient-only invitation, consent and read-only scope passed',flush=True)
 change=str(uuid.uuid4())
 corrected=call(ot,{'action':'correct_record','recordId':key,'expectedVersion':1,'kind':'pain','idempotencyKey':change})
 row=next(r for r in corrected['records'] if r['id']==key)
 assert row['meta']['versionId']=='2' and row['valueQuantity']['value']==3
 call(ot,{'action':'correct_record','recordId':key,'expectedVersion':1,'kind':'pain','idempotencyKey':str(uuid.uuid4())},expected=409)
 retry=call(ot,{'action':'correct_record','recordId':key,'expectedVersion':1,'kind':'pain','idempotencyKey':change})
 assert next(r for r in retry['records'] if r['id']==key)['meta']['versionId']=='2'
 hist=call(ot,{'action':'record_history','recordId':key})
 assert [r['version'] for r in hist['versions']]==[2,1]
 assert hist['versions'][1]['record']['valueQuantity']['value']==5
 exported=call(ot,{'action':'export_records'})
 assert exported['activeRecordCount']==1 and exported['versionCount']==2 and len(exported['bundle']['entry'])==2
 assert len(exported['history'])==2 and key in exported['csv']
 print('Correction, stale rejection, retry, immutable history and FHIR/CSV export passed',flush=True)
 voided=call(ot,{'action':'void_record','recordId':key,'expectedVersion':2,'idempotencyKey':str(uuid.uuid4())})
 assert len(voided['records'])==0 and any(r['resource_id']==key for r in voided['voided'])
 history=call(ot,{'action':'record_history','recordId':key})
 assert [r['operation'] for r in history['versions']]==['void','correct','create']
 ex=call(ot,{'action':'export_records'})
 assert ex['activeRecordCount']==0 and ex['versionCount']==3
 print('Void excluded from active views and preserved all three revisions',flush=True)
 call(ot,{'action':'revoke_caregiver','recipient':caregiver})
 call(ct,{'action':'read_shared','patientId':patient},expected=403)
 call(ct,{'action':'accept_caregiver_invite','code':code},expected=400)
 assert call(ct)['shared']==[]
 print('Revoked caregiver denied immediately, and old invite cannot regrant access',flush=True)
 # Withdrawal blocks future collection and preserves access/export.
 withdrawn=call(ot,{'action':'set_consent','choice':'collection','state':'withdrawn','version':'preview-2026-12-30'})
 assert withdrawn['privacyConsent']['collection']=='withdrawn'
 call(ot,{'action':'log_sample','kind':'pain','idempotencyKey':str(uuid.uuid4())},expected=403)
 privacy=call(ot,{'action':'privacy_access_report'})
 assert privacy['consentHistory'] and privacy['disclosureRecipients']
 call(ot,{'action':'set_consent','choice':'collection','state':'accepted','version':'preview-2026-12-30'})
 # Obtain an explicit new grant, then withdraw sharing and verify it does not auto-regrant.
 inv=call(ot,{'action':'create_caregiver_invite','recipient':caregiver})['inviteCode']
 call(ct,{'action':'accept_caregiver_invite','code':inv})
 call(ot,{'action':'set_consent','choice':'sharing','state':'withdrawn','version':'preview-2026-12-30'})
 call(ct,{'action':'read_shared','patientId':patient},expected=403)
 call(ot,{'action':'set_consent','choice':'sharing','state':'accepted','version':'preview-2026-12-30'})
 call(ct,{'action':'read_shared','patientId':patient},expected=403)
 print('Collection withdrawal, separate sharing withdrawal, disclosure access report and no automatic regrant passed',flush=True)
 # Obtain an explicit new grant, then request deletion only for the isolated fixture.
 invited=call(ot,{'action':'create_caregiver_invite','recipient':caregiver})['inviteCode']
 call(ct,{'action':'accept_caregiver_invite','code':invited})
 call(ct,{'action':'read_shared','patientId':patient})
 call(ot,{'action':'request_deletion','confirm':'WRONG'},expected=400)
 call(ct,{'action':'request_deletion','confirm':'DELETE TEST WORKSPACE'},expected=403)
 deletion=call(ot,{'action':'request_deletion','confirm':'DELETE TEST WORKSPACE'})
 assert deletion['deletionPending'] and deletion['activePurgedAt'] is None
 assert call(ot)['deletionPending'] and 'records' not in call(ot)
 assert call(ot,{'action':'create_profile'})['deletionPending']
 call(ct,{'action':'read_shared','patientId':patient},expected=403)
 call(ct,{'action':'accept_caregiver_invite','code':invited},expected=400)
 assert call(ct)['shared']==[]
 print('Explicit deletion request, owner-only confirmation, blocked recreation, caregiver and invite denial passed',flush=True)
 print('ALL LIVE DATA CONTROL CHECKS PASSED',flush=True)
finally:
 for i in ids:
  for attempt in range(4):
   c,r=clerk('/users/'+i,'DELETE')
   if c==404 or c<300 and r.get('deleted'):break
   time.sleep(2**attempt)
  print('Deleted isolated test identity:',c==404 or c<300 and r.get('deleted'),flush=True)
