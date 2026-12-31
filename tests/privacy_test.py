import sqlite3,unittest,pathlib
ROOT=pathlib.Path(__file__).parents[1]
class PrivacyTest(unittest.TestCase):
 def setUp(self):
  self.db=sqlite3.connect(':memory:');self.ledger=sqlite3.connect(':memory:')
  for m in sorted((ROOT/'migrations').glob('*.sql')):self.db.executescript(m.read_text())
  for m in sorted((ROOT/'ledger_migrations').glob('*.sql')):self.ledger.executescript(m.read_text())
  self.db.execute("INSERT INTO patients(id,owner_subject) VALUES ('p','owner')")
  self.db.execute("INSERT INTO patient_grants VALUES ('p','owner','owner',1,1,NULL),('p','caregiver','caregiver',1,0,NULL)")
  self.db.execute("INSERT INTO agent_grants(patient_id,actor_subject,client_id,can_read,can_record,approved_at) VALUES ('p','owner','client',1,1,'now')")
  self.db.execute("INSERT INTO caregiver_invites(patient_id,owner_subject,recipient_subject,token_hash,status) VALUES ('p','owner','caregiver','h','pending')")
  self.db.commit();self.ledger.commit()
 def ready(self):
  a=self.ledger.execute("SELECT epoch FROM authority WHERE singleton=1 AND pending=0").fetchone()
  b=self.db.execute("SELECT epoch FROM privacy_epoch WHERE singleton=1").fetchone()
  return a is not None and a==b
 def begin(self,epoch):
  self.ledger.execute("UPDATE authority SET epoch=?,pending=1 WHERE singleton=1 AND epoch=? AND pending=0",(epoch+1,epoch))
  self.ledger.execute("INSERT INTO authority_events(epoch,action,owner_hash) SELECT ?,?,? WHERE changes()=1",(epoch+1,'request_deletion','opaque-owner-hash'))
  return self.ledger.execute("SELECT epoch FROM authority_events WHERE epoch=? AND changes()=1",(epoch+1,)).fetchone()
 def finish(self,epoch):
  self.db.execute("UPDATE privacy_epoch SET epoch=? WHERE singleton=1 AND epoch=?",(epoch,epoch-1))
  self.ledger.execute("UPDATE authority SET pending=0 WHERE singleton=1 AND epoch=? AND pending=1",(epoch,))
 def test_fence_rejects_pending_and_snapshot(self):
  self.assertTrue(self.ready())
  self.assertEqual(self.begin(0),(1,))
  self.assertFalse(self.ready())
  self.assertIsNone(self.begin(0))
  self.finish(1);self.assertTrue(self.ready())
  self.db.execute("UPDATE privacy_epoch SET epoch=0")
  self.assertFalse(self.ready())
 def test_deletion_tombstone_and_revocation(self):
  self.begin(0)
  self.ledger.execute("INSERT INTO deletion_requests(owner_hash,patient_id,epoch) VALUES ('opaque-owner-hash','p',1)")
  self.db.execute("UPDATE patient_grants SET can_read=0,can_record=0,revoked_at='now' WHERE patient_id='p'")
  self.db.execute("UPDATE agent_grants SET can_read=0,can_record=0,revoked_at='now' WHERE patient_id='p'")
  self.db.execute("UPDATE caregiver_invites SET status='revoked' WHERE patient_id='p'")
  self.finish(1)
  self.assertTrue(self.ready())
  self.assertEqual(self.db.execute("SELECT count(*) FROM patient_grants WHERE revoked_at IS NULL").fetchone(),(0,))
  self.assertEqual(self.db.execute("SELECT count(*) FROM agent_grants WHERE revoked_at IS NULL").fetchone(),(0,))
  self.assertEqual(self.db.execute("SELECT status FROM caregiver_invites").fetchone(),('revoked',))
  self.assertEqual(self.ledger.execute("SELECT count(*) FROM deletion_completion").fetchone(),(0,))
  with self.assertRaises(sqlite3.IntegrityError):self.ledger.execute("DELETE FROM deletion_requests")
  with self.assertRaises(sqlite3.IntegrityError):self.ledger.execute("UPDATE authority_events SET action='x'")
 def test_interrupted_operation_stays_closed(self):
  self.begin(0)
  self.db.execute("UPDATE privacy_epoch SET epoch=1")
  self.assertFalse(self.ready())
if __name__=='__main__':unittest.main()
