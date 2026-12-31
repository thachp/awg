import unittest,sqlite3,pathlib
ROOT=pathlib.Path(__file__).parents[1]
class ConsentTest(unittest.TestCase):
 def setUp(self):
  self.db=sqlite3.connect(':memory:')
  for p in sorted((ROOT/'migrations').glob('*.sql')):self.db.executescript(p.read_text())
  self.db.execute("INSERT INTO patients(id,owner_subject) VALUES ('p','owner')")
  self.db.execute("INSERT INTO patient_grants VALUES ('p','owner','owner',1,1,NULL),('p','caregiver','caregiver',1,0,NULL)")
  self.db.execute("INSERT INTO agent_grants(patient_id,actor_subject,client_id,can_read,can_record,can_import,can_export,can_revise,approved_at) VALUES ('p','owner','c',1,1,1,1,1,'now')")
 def test_choices_separate_and_audited(self):
  self.db.execute("INSERT INTO consumer_consents VALUES ('hash','accepted','pending','preview-2026-12-30')")
  self.assertEqual(self.db.execute("SELECT collection,sharing FROM consumer_consents").fetchone(),('accepted','pending'))
  self.db.execute("INSERT INTO consumer_consent_events(owner_hash,choice,state,policy_version) VALUES ('hash','collection','accepted','preview-2026-12-30')")
  with self.assertRaises(sqlite3.IntegrityError):self.db.execute("DELETE FROM consumer_consent_events")
  self.db.execute("INSERT INTO disclosure_events(patient_id,recipient_kind,recipient_ref,operation) VALUES ('p','assistant','c','get_my_test_records')")
  with self.assertRaises(sqlite3.IntegrityError):self.db.execute("UPDATE disclosure_events SET recipient_ref='x'")
 def test_collection_withdrawal_keeps_owner_read(self):
  self.db.execute("UPDATE patient_grants SET can_record=0 WHERE actor_subject='owner' AND role='owner'")
  self.db.execute("UPDATE agent_grants SET can_record=0,can_import=0,can_revise=0")
  self.assertEqual(self.db.execute("SELECT can_read,can_record FROM patient_grants WHERE role='owner'").fetchone(),(1,0))
  self.assertEqual(self.db.execute("SELECT can_read,can_record,can_import,can_revise FROM agent_grants").fetchone(),(1,0,0,0))
 def test_sharing_withdrawal(self):
  self.db.execute("UPDATE patient_grants SET can_read=0,can_record=0,revoked_at='now' WHERE role='caregiver'")
  self.db.execute("UPDATE agent_grants SET can_read=0,can_record=0,can_export=0,can_import=0,can_revise=0,revoked_at='now'")
  self.assertEqual(self.db.execute("SELECT can_read FROM patient_grants WHERE role='owner'").fetchone(),(1,))
  self.assertEqual(self.db.execute("SELECT count(*) FROM agent_grants WHERE revoked_at IS NULL AND can_read=1").fetchone(),(0,))
if __name__=='__main__':unittest.main()
