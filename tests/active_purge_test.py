import sys,unittest,sqlite3,pathlib,json
ROOT=pathlib.Path(__file__).parents[1];sys.path.insert(0,str(ROOT/'scripts'))
from plan_active_purge import plan
P='11111111111111111111111111111111';A='user_synthetic'
class ActivePurgeTest(unittest.TestCase):
 def setUp(self):
  self.db=sqlite3.connect(':memory:');self.db.execute("PRAGMA foreign_keys=ON")
  for p in sorted((ROOT/'migrations').glob('*.sql')):self.db.executescript(p.read_text())
  self.db.execute("INSERT INTO patients(id,owner_subject) VALUES (?,?),('other','user_other')",(P,A))
  self.db.execute("INSERT INTO patient_grants VALUES (?,?,'owner',0,0,'now'),('other','user_other','owner',1,1,NULL)",(P,A))
  for p in (P,'other'):
   self.db.execute("INSERT INTO resource_versions(patient_id,resource_id,version,resource_type,effective_at,actor_subject,operation,idempotency_key,resource_json) VALUES (?,'r',1,'Observation','2026-12-30',?,'create','r',?)",(p,A,json.dumps({'resourceType':'Observation','id':'r','subject':{'reference':'Patient/'+p}})))
  self.db.commit()
 def run_plan(self,epoch):
  self.db.execute("BEGIN")
  try:
   for q in plan(P,A,epoch):self.db.execute(q['sql'],q['params'])
   self.db.commit()
  except:self.db.rollback();raise
 def test_active_purge_preserves_other_and_triggers(self):
  self.run_plan(0)
  self.assertEqual(self.db.execute("SELECT id FROM patients").fetchall(),[('other',)])
  self.assertEqual(self.db.execute("SELECT epoch FROM privacy_epoch").fetchone(),(1,))
  with self.assertRaises(sqlite3.IntegrityError):self.db.execute("DELETE FROM resource_versions")
 def test_wrong_epoch_rolls_back(self):
  with self.assertRaises(sqlite3.IntegrityError):self.run_plan(1)
  self.assertEqual(self.db.execute("SELECT count(*) FROM resource_versions").fetchone(),(2,))
  with self.assertRaises(sqlite3.IntegrityError):self.db.execute("DELETE FROM resource_versions WHERE patient_id=?",(P,))
 def test_active_grant_refused(self):
  self.db.execute("UPDATE patient_grants SET can_read=1,revoked_at=NULL WHERE patient_id=?",(P,));self.db.commit()
  with self.assertRaises(sqlite3.IntegrityError):self.run_plan(0)
  self.assertEqual(self.db.execute("SELECT count(*) FROM patients").fetchone(),(2,))
if __name__=='__main__':unittest.main()
