import unittest,tempfile,sqlite3,json,hashlib,sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).parents[1]/'scripts'))
from purge_synthetic import purge
class PurgeTest(unittest.TestCase):
 def setUp(self):
  self.tmp=tempfile.TemporaryDirectory();self.addCleanup(self.tmp.cleanup)
  self.cur,self.ledger,self.out=[Path(self.tmp.name)/x for x in ['current','ledger','output']]
  root=Path(__file__).parents[1]
  with sqlite3.connect(self.cur) as db:
   for m in sorted((root/'migrations').glob('*.sql')):db.executescript(m.read_text())
   db.execute("INSERT INTO patients(id,owner_subject) VALUES ('p','user_owner'),('other','user_other')")
   db.execute("INSERT INTO patient_grants VALUES ('p','user_owner','owner',0,0,'now'),('other','user_other','owner',1,1,NULL)")
   for p in ['p','other']:
    db.execute("INSERT INTO resource_versions(patient_id,resource_id,version,resource_type,effective_at,actor_subject,operation,idempotency_key,resource_json) VALUES (?,'r',1,'Observation','2026-12-30','user_owner','create','r',?)",(p,json.dumps({'resourceType':'Observation','id':'r','subject':{'reference':'Patient/'+p}})))
   db.execute("INSERT INTO audit_events(actor_subject,patient_id,source,operation,outcome,resource_id) VALUES ('user_owner','p','web','resource.create','success','r')")
  with sqlite3.connect(self.ledger) as db:
   for m in sorted((root/'ledger_migrations').glob('*.sql')):db.executescript(m.read_text())
   self.h=hashlib.sha256(b'awg-privacy-v1:user_owner').hexdigest()
   db.execute("INSERT INTO authority_events(epoch,action,owner_hash) VALUES (0,'request_deletion',?)",(self.h,))
   db.execute("INSERT INTO deletion_requests(owner_hash,patient_id,epoch) VALUES (?,'p',0)",(self.h,))
 def test_purge_only_confirmed_in_candidate(self):
  result=purge(self.cur,self.ledger,self.out,'p')
  self.assertTrue(result['candidate_only']);self.assertFalse(result['backup_deletion_verified'])
  with sqlite3.connect(self.out) as db:
   self.assertEqual(db.execute("SELECT id FROM patients").fetchall(),[('other',)])
   self.assertEqual(db.execute("SELECT patient_id FROM resource_versions").fetchall(),[('other',)])
   self.assertEqual(db.execute("SELECT count(*) FROM audit_events WHERE patient_id='p'").fetchone(),(0,))
   with self.assertRaises(sqlite3.IntegrityError):db.execute("DELETE FROM resource_versions")
  with sqlite3.connect(self.cur) as db:self.assertEqual(db.execute("SELECT count(*) FROM patients").fetchone(),(2,))
  with sqlite3.connect(self.ledger) as db:self.assertEqual(db.execute("SELECT count(*) FROM deletion_completion").fetchone(),(0,))
 def test_refuse_unrequested(self):
  with self.assertRaises(ValueError):purge(self.cur,self.ledger,self.out,'other')
 def test_refuse_active(self):
  with sqlite3.connect(self.cur) as db:db.execute("UPDATE patient_grants SET revoked_at=NULL WHERE patient_id='p'")
  with self.assertRaises(ValueError):purge(self.cur,self.ledger,self.out,'p')
 def test_refuse_stale_epoch(self):
  with sqlite3.connect(self.ledger) as db:db.execute("UPDATE authority SET epoch=1")
  with self.assertRaises(ValueError):purge(self.cur,self.ledger,self.out,'p')
if __name__=='__main__':unittest.main()
