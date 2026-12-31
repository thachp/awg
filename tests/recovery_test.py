import unittest, tempfile, sqlite3, json, sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).parents[1]/'scripts'))
from recover_synthetic import recover

class RecoveryTest(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.cur,self.old,self.out,self.ledger=[Path(self.tmp.name)/x for x in ('current.db','old.db','candidate.db','authority.db')]
        with sqlite3.connect(self.ledger) as db:
            for m in sorted((Path(__file__).parents[1]/'ledger_migrations').glob('*.sql')):db.executescript(m.read_text())
        with sqlite3.connect(self.old) as db:
            for m in sorted((Path(__file__).parents[1]/'migrations').glob('*.sql')):db.executescript(m.read_text())
            db.execute("INSERT INTO patients(id,owner_subject) VALUES ('p','user_owner')")
            db.execute("INSERT INTO patient_grants VALUES ('p','user_owner','owner',1,1,NULL),('p','user_caregiver','caregiver',1,0,NULL)")
            db.execute("INSERT INTO agent_grants(patient_id,actor_subject,client_id,can_read,can_record,approved_at) VALUES ('p','user_owner','client',1,1,'now')")
            db.execute("INSERT INTO caregiver_invites(patient_id,owner_subject,recipient_subject,token_hash,status) VALUES ('p','user_owner','user_caregiver','hash','pending')")
            r=json.dumps({'resourceType':'Observation','id':'r','subject':{'reference':'Patient/p'}})
            db.execute("INSERT INTO resource_versions(patient_id,resource_id,version,resource_type,effective_at,actor_subject,operation,idempotency_key,resource_json) VALUES ('p','r',1,'Observation','2026-12-30','user_owner','create','r',?)",(r,))
            db.execute("INSERT INTO audit_events(actor_subject,patient_id,source,operation,outcome,resource_id) VALUES ('user_owner','p','web','resource.create','success','r')")
        with sqlite3.connect(self.old) as src,sqlite3.connect(self.cur) as dst:src.backup(dst)
        with sqlite3.connect(self.cur) as db:
            db.execute("UPDATE patient_grants SET revoked_at='now' WHERE role='caregiver'")
            db.execute("UPDATE agent_grants SET revoked_at='now',can_read=0,can_record=0")
            db.execute("UPDATE caregiver_invites SET status='revoked'")
            # Simulated loss, not a supported production delete.
            db.execute("DROP TRIGGER resource_no_delete")
            db.execute("DELETE FROM resource_versions")
            db.execute("CREATE TRIGGER resource_no_delete BEFORE DELETE ON resource_versions BEGIN SELECT RAISE(ABORT,'resource versions are immutable'); END")
    def test_recover_preserves_current_grants(self):
        self.assertEqual(recover(self.cur,self.old,self.out,[('p','r')],self.ledger)['versions'],1)
        with sqlite3.connect(self.out) as db:
            self.assertEqual(db.execute("SELECT revoked_at FROM patient_grants WHERE role='caregiver'").fetchone(),('now',))
            self.assertEqual(db.execute("SELECT revoked_at,can_read,can_record FROM agent_grants").fetchone(),('now',0,0))
            self.assertEqual(db.execute("SELECT status FROM caregiver_invites").fetchone(),('revoked',))
            self.assertEqual(db.execute("SELECT count(*) FROM resource_versions").fetchone(),(1,))
            self.assertEqual(db.execute("SELECT count(*) FROM recovery_events").fetchone(),(1,))
            with self.assertRaises(sqlite3.IntegrityError):db.execute("DELETE FROM recovery_events")
        with sqlite3.connect(self.cur) as db:self.assertEqual(db.execute("SELECT count(*) FROM resource_versions").fetchone(),(0,))
    def test_refuse_voided(self):
        with sqlite3.connect(self.cur) as db:db.execute("INSERT INTO record_control_events(patient_id,actor_subject,resource_id,operation,source,outcome) VALUES ('p','user_owner','r','void','web','success')")
        with self.assertRaises(ValueError):recover(self.cur,self.old,self.out,[('p','r')],self.ledger)
        self.assertFalse(self.out.exists())
    def test_refuse_stale(self):
        with sqlite3.connect(self.cur) as db:db.execute("INSERT INTO record_control_events(patient_id,actor_subject,resource_id,operation,source,outcome) VALUES ('p','user_owner','r','correct','web','success')")
        with self.assertRaises(ValueError):recover(self.cur,self.old,self.out,[('p','r')],self.ledger)
    def test_refuse_revoked_owner(self):
        with sqlite3.connect(self.cur) as db:db.execute("UPDATE patient_grants SET revoked_at='now' WHERE role='owner'")
        with self.assertRaises(ValueError):recover(self.cur,self.old,self.out,[('p','r')],self.ledger)
    def test_refuse_existing(self):
        with sqlite3.connect(self.old) as src,sqlite3.connect(self.cur) as dst:src.backup(dst)
        with self.assertRaises(ValueError):recover(self.cur,self.old,self.out,[('p','r')],self.ledger)
    def test_refuse_unapproved(self):
        with self.assertRaises(ValueError):recover(self.cur,self.old,self.out,[],self.ledger)
    def test_refuse_wrong_patient(self):
        with self.assertRaises(ValueError):recover(self.cur,self.old,self.out,[('wrong','r')],self.ledger)
    def test_reject_stale_authority(self):
        with sqlite3.connect(self.ledger) as db:db.execute("UPDATE authority SET epoch=1")
        with self.assertRaises(ValueError):recover(self.cur,self.old,self.out,[('p','r')],self.ledger)
    def test_reject_personal_data_copy(self):
        with sqlite3.connect(self.cur) as db:
            db.execute("INSERT INTO personal_journals(owner_hash,collection,policy_version) VALUES ('fixture',1,'fixture')")
        with self.assertRaises(ValueError):recover(self.cur,self.old,self.out,[('p','r')],self.ledger)
        self.assertFalse(self.out.exists())
    def test_reject_deleted(self):
        with sqlite3.connect(self.ledger) as db:
            db.execute("INSERT INTO authority_events(epoch,action,owner_hash) VALUES (0,'request_deletion','opaque')")
            db.execute("INSERT INTO deletion_requests(owner_hash,patient_id,epoch) VALUES ('opaque','p',0)")
        with self.assertRaises(ValueError):recover(self.cur,self.old,self.out,[('p','r')],self.ledger)
if __name__=='__main__': unittest.main()
