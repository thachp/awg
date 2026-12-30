"""Use synthetic data only; tests the database constraints, not runtime grants."""
import sqlite3
from pathlib import Path
import unittest
import json
SQL=(Path(__file__).parents[1]/'migrations'/'0001_synthetic_patient.sql').read_text()
class SchemaTest(unittest.TestCase):
    def setUp(self):
        self.db=sqlite3.connect(':memory:')
        self.db.executescript(SQL)
        self.db.executescript((Path(__file__).parents[1]/"migrations"/"0002_agent_grants.sql").read_text())
        self.db.executescript((Path(__file__).parents[1]/"migrations"/"0003_synthetic_import.sql").read_text())
        self.db.executescript((Path(__file__).parents[1]/"migrations"/"0004_auto_import.sql").read_text())
        self.db.execute("INSERT INTO patients(id,owner_subject) VALUES ('p1','user_test_a'),('p2','user_test_b')")
        self.db.execute("INSERT INTO patient_grants VALUES ('p1','user_test_a','owner',1,1,NULL),('p2','user_test_b','owner',1,1,NULL)")
    def grant_read(self,subject,patient):
        return self.db.execute("SELECT 1 FROM patient_grants WHERE actor_subject=? AND patient_id=? AND can_read=1 AND revoked_at IS NULL",(subject,patient)).fetchone()
    def test_cross_scope_and_revocation(self):
        self.assertIsNotNone(self.grant_read('user_test_a','p1'))
        self.assertIsNone(self.grant_read('user_test_a','p2'))
        self.db.execute("UPDATE patient_grants SET revoked_at='2026-12-30' WHERE actor_subject='user_test_a'")
        self.assertIsNone(self.grant_read('user_test_a','p1'))
    def test_subject_reference_and_replay(self):
        def create(p,key,subject='p1'):
            self.db.execute("INSERT INTO resource_versions(patient_id,resource_id,version,resource_type,effective_at,actor_subject,operation,idempotency_key,resource_json) VALUES (?,'r1',1,'Observation','2026-12-30','user_test_a','create',?,?)",(p,key,json.dumps({'resourceType':'Observation','id':'r1','subject':{'reference':'Patient/'+subject}})))
        create('p1','same')
        with self.assertRaises(sqlite3.IntegrityError): create('p1','same')
        with self.assertRaises(sqlite3.IntegrityError): create('p2','other')
        with self.assertRaises(sqlite3.IntegrityError): self.db.execute("UPDATE resource_versions SET operation='void'")
    def test_agent_grant_gate_and_audit(self):
        self.db.execute("INSERT INTO agent_grants(patient_id,actor_subject,client_id) VALUES ('p1','user_test_a','client_a')")
        gate="EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?2 AND actor_subject=?1 AND can_read=1 AND revoked_at IS NULL) AND (?3='' OR EXISTS(SELECT 1 FROM agent_grants WHERE patient_id=?2 AND actor_subject=?1 AND client_id=?3 AND can_read=1 AND approved_at IS NOT NULL AND revoked_at IS NULL))"
        allowed=lambda actor,patient,client: bool(self.db.execute("SELECT 1 WHERE "+gate,(actor,patient,client)).fetchone())
        self.assertFalse(allowed('user_test_a','p1','client_a'))
        self.assertTrue(allowed('user_test_a','p1',''))
        self.db.execute("UPDATE agent_grants SET can_read=1,can_record=1,approved_at='now' WHERE client_id='client_a'")
        self.assertTrue(allowed('user_test_a','p1','client_a'))
        self.assertFalse(allowed('user_test_b','p1','client_a'))
        self.assertFalse(allowed('user_test_a','p1','client_b'))
        self.assertFalse(allowed('user_test_a','p2','client_a'))
        self.db.execute("UPDATE agent_grants SET revoked_at='now' WHERE client_id='client_a'")
        self.assertFalse(allowed('user_test_a','p1','client_a'))
        self.db.execute("INSERT INTO agent_access_events(actor_subject,patient_id,client_id,operation,outcome) VALUES ('user_test_a','p1','client_a','revoked','success')")
        with self.assertRaises(sqlite3.IntegrityError): self.db.execute("DELETE FROM agent_access_events")
    def test_import_gate_and_duplicate_across_batches(self):
        self.db.execute("INSERT INTO agent_grants(patient_id,actor_subject,client_id,can_read,can_record,approved_at) VALUES ('p1','user_test_a','client_a',1,1,'now')")
        self.db.execute("INSERT INTO import_batches(patient_id,actor_subject,requester_client_id,batch_id,fixture,status) VALUES ('p1','user_test_a','client_a','batch1','sample-history-v1','pending')")
        source=(Path(__file__).parents[1]/'src'/'storage.rs').read_text()
        import re
        base=re.search(r'const IMPORT_GATE:\s*&str\s*=\s*"([^"]+)";',source).group(1)
        gate=base+" AND EXISTS(SELECT 1 FROM import_batches WHERE patient_id=?2 AND actor_subject=?1 AND batch_id=?4 AND requester_client_id=?3 AND status='approved' AND (approval_mode='manual' OR EXISTS(SELECT 1 FROM patient_import_settings WHERE patient_id=?2 AND auto_import=1)))"
        snippets=re.findall(r'format!\("([^"]*\{gate\}[^"]*)"\)',source)
        insert=next(x for x in snippets if 'INSERT INTO resource_versions' in x and '?8' in x).replace('{gate}',gate)
        audit=next(x for x in snippets if "INSERT INTO audit_events" in x and "changes()=1" in x and "?6,'resource.create'" in x).replace('{gate}',gate)
        count=next(x for x in snippets if 'inserted_count=inserted_count+' in x).replace('{gate}',gate)
        raw=json.dumps({'resourceType':'Observation','id':'fixture-history-v1-1','subject':{'reference':'Patient/p1'}})
        def commit(batch,client='client_a'):
            self.db.execute(insert,('user_test_a','p1',client,batch,'fixture-history-v1-1','Observation','2026-12-20T08:00:00Z',raw))
            self.db.execute(audit,('user_test_a','p1',client,batch,'fixture-history-v1-1','mcp'))
            self.db.execute(count,('user_test_a','p1',client,batch,'fixture-history-v1-1'))
        commit('batch1')
        self.assertEqual(self.db.execute('SELECT count(*) FROM resource_versions').fetchone()[0],0)
        self.db.execute("UPDATE import_batches SET status='approved' WHERE batch_id='batch1'")
        commit('batch1','wrong_client')
        self.assertEqual(self.db.execute('SELECT count(*) FROM resource_versions').fetchone()[0],0)
        commit('batch1')
        self.assertEqual(self.db.execute('SELECT count(*) FROM resource_versions').fetchone()[0],1)
        self.assertEqual(self.db.execute("SELECT inserted_count FROM import_batches WHERE batch_id='batch1'").fetchone()[0],1)
        self.db.execute("UPDATE import_batches SET status='committed' WHERE batch_id='batch1'")
        commit('batch1')
        self.db.execute("INSERT INTO import_batches(patient_id,actor_subject,requester_client_id,batch_id,fixture,status) VALUES ('p1','user_test_a','client_a','batch2','sample-history-v1','approved')")
        commit('batch2')
        self.assertEqual(self.db.execute("SELECT inserted_count FROM import_batches WHERE batch_id='batch2'").fetchone()[0],0)
        self.assertEqual(self.db.execute('SELECT count(*) FROM resource_versions').fetchone()[0],1)
        self.assertEqual(self.db.execute("SELECT outcome FROM audit_events WHERE operation='resource.create' ORDER BY id").fetchall(),[('success',),('duplicate',)])
        self.db.execute("UPDATE agent_grants SET revoked_at='now' WHERE client_id='client_a'")
        self.db.execute("INSERT INTO import_batches(patient_id,actor_subject,requester_client_id,batch_id,fixture,status) VALUES ('p1','user_test_a','client_a','batch3','sample-history-v1','approved')")
        commit('batch3')
        self.assertEqual(self.db.execute("SELECT inserted_count FROM import_batches WHERE batch_id='batch3'").fetchone()[0],0)
    def test_auto_import_opt_in_and_opt_out(self):
        self.db.execute("INSERT INTO agent_grants(patient_id,actor_subject,client_id,can_read,can_record,approved_at) VALUES ('p1','user_test_a','client_a',1,1,'now')")
        self.db.execute("INSERT INTO import_batches(patient_id,actor_subject,requester_client_id,batch_id,fixture,status) VALUES ('p1','user_test_a','client_a','batch1','sample-history-v1','pending')")
        import re
        source=(Path(__file__).parents[1]/'src'/'storage.rs').read_text()
        base=re.search(r'const IMPORT_GATE:\s*&str\s*=\s*"([^"]+)";',source).group(1)
        sql=next(x for x in re.findall(r'format!\("([^"]*\{IMPORT_GATE\}[^"]*)"\)',source) if "approval_mode='auto'" in x and "UPDATE import_batches" in x).replace('{IMPORT_GATE}',base)
        params=('user_test_a','p1','client_a','batch1')
        def status():return self.db.execute("SELECT status,approval_mode FROM import_batches WHERE batch_id='batch1'").fetchone()
        self.db.execute(sql,params)
        self.assertEqual(status(),('pending','manual'))
        self.db.execute("INSERT INTO patient_import_settings(patient_id,auto_import) VALUES ('p2',1)")
        self.db.execute(sql,params)
        self.assertEqual(status(),('pending','manual'))
        self.db.execute("INSERT INTO patient_import_settings(patient_id,auto_import) VALUES ('p1',1)")
        self.db.execute(sql,params)
        self.assertEqual(status(),('approved','auto'))
        gate=base+" AND EXISTS(SELECT 1 FROM import_batches WHERE patient_id=?2 AND actor_subject=?1 AND batch_id=?4 AND requester_client_id=?3 AND status='approved' AND (approval_mode='manual' OR EXISTS(SELECT 1 FROM patient_import_settings WHERE patient_id=?2 AND auto_import=1)))"
        self.assertIsNotNone(self.db.execute("SELECT 1 WHERE "+gate,params).fetchone())
        self.db.execute("UPDATE patient_import_settings SET auto_import=0 WHERE patient_id='p1'")
        self.assertIsNone(self.db.execute("SELECT 1 WHERE "+gate,params).fetchone())
        self.db.execute("UPDATE import_batches SET approval_mode='manual' WHERE batch_id='batch1'")
        self.assertIsNotNone(self.db.execute("SELECT 1 WHERE "+gate,params).fetchone())
        self.db.execute("UPDATE agent_grants SET revoked_at='now' WHERE client_id='client_a'")
        self.assertIsNone(self.db.execute("SELECT 1 WHERE "+gate,params).fetchone())
    def test_audit_append_only(self):
        self.db.execute("INSERT INTO audit_events(actor_subject,patient_id,source,operation,outcome) VALUES ('user_test_a','p1','web','resource.read','success')")
        with self.assertRaises(sqlite3.IntegrityError): self.db.execute("UPDATE audit_events SET outcome='denied'")
        with self.assertRaises(sqlite3.IntegrityError): self.db.execute("DELETE FROM audit_events")
if __name__=='__main__':unittest.main()
