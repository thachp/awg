import sqlite3, pathlib, unittest, hashlib, json, re
ROOT=pathlib.Path(__file__).parents[1]
def migrate(folder):
 d=sqlite3.connect(':memory:');d.execute('PRAGMA foreign_keys=ON')
 for f in sorted((ROOT/folder).glob('*.sql')):d.executescript(f.read_text())
 return d
SRC=(ROOT/'src/personal.rs').read_text()
def constant(name):return re.search(r'const '+name+r'\s*:\s*&str\s*=\s*"([^"]+)"\s*;',SRC).group(1)
GATE=constant('GATE'); READ=constant('MCP_READ'); WRITE=constant('MCP_WRITE'); VERSION=constant('VERSION'); CLIENT=constant('CHATGPT')
A=hashlib.sha256(b'fixture-A').hexdigest();B=hashlib.sha256(b'fixture-B').hexdigest()
class Journal(unittest.TestCase):
 def setUp(self):self.db=migrate('migrations'); self.ledger=migrate('ledger_migrations')
 def consent(self,h):
  self.db.execute('INSERT INTO personal_journals(owner_hash,collection,policy_version) VALUES(?,1,?)',(h,VERSION))
  self.db.execute('INSERT INTO personal_journal_keys(owner_hash,wrapped_dek) VALUES(?,?)',(h,json.dumps({'v':'v1','nonce':'fixture-nonce','ct':'wrapped-test-key'})))
 def grant(self,h,read,write,client=CLIENT):self.db.execute('INSERT INTO personal_assistant_grants VALUES(?,?,?,?) ON CONFLICT(owner_hash,client_id) DO UPDATE SET can_read=excluded.can_read,can_write=excluded.can_write',(h,client,read,write))
 def permitted(self,h,client,operation):return self.db.execute('SELECT 1 WHERE '+GATE+' AND '+(READ if operation=='read' else WRITE),(h,VERSION,client)).fetchone() is not None
 def log(self,h,client,key,hash_='A'*43):
  r=json.dumps({'id':key,'schema':'awg-personal-a256gcm-v1','nonce':'fixture-nonce','ct':'fictional-opaque-envelope'})
  gate=GATE+' AND '+(WRITE if client else "(?3='')")
  return self.db.execute('INSERT INTO personal_records(owner_hash,resource_id,idempotency_key,request_hash,effective_at,kind,resource_json) SELECT ?1,?4,?4,?5,?6,?7,?8 WHERE '+gate+' ON CONFLICT(owner_hash,idempotency_key) DO NOTHING',(h,VERSION,client,key,hash_,'2026-12-30T17:00:00-08:00','encrypted',r)).rowcount
 def read(self,h,c):return self.db.execute('SELECT resource_id FROM personal_records WHERE owner_hash=?1 AND '+GATE+' AND '+READ+' AND voided_at IS NULL',(h,VERSION,c)).fetchall()
 def test_collection_and_separate_scope(self):
  self.assertEqual(self.log(A,'','a'),0);self.consent(A)
  self.assertEqual(self.log(A,CLIENT,'a'),0);self.assertEqual(self.log(A,'','a'),1)
  self.grant(A,1,0);self.assertEqual(self.read(A,CLIENT),[('a',)]);self.assertEqual(self.log(A,CLIENT,'b'),0)
  self.grant(A,0,1);self.assertEqual(self.read(A,CLIENT),[]);self.assertEqual(self.log(A,CLIENT,'b'),1)
 def test_new_collection_consent_does_not_restore_prior_assistant_grant(self):
  self.consent(A);self.consent(B);self.grant(A,1,1);self.grant(B,1,1)
  self.db.execute("UPDATE personal_journals SET policy_version='old' WHERE owner_hash=?",(A,))
  self.assertFalse(self.permitted(A,CLIENT,'read'))
  self.db.execute(constant('RESET_OUTDATED_GRANTS'),(A,VERSION))
  self.db.execute("UPDATE personal_journals SET collection=1,policy_version=? WHERE owner_hash=?",(VERSION,A))
  self.assertFalse(self.permitted(A,CLIENT,'read'));self.assertFalse(self.permitted(A,CLIENT,'write'))
  self.assertTrue(self.permitted(B,CLIENT,'read'))
  self.grant(A,1,0);self.assertTrue(self.permitted(A,CLIENT,'read'));self.assertFalse(self.permitted(A,CLIENT,'write'))
 def test_isolation_and_client_binding(self):
  self.consent(A);self.consent(B);self.grant(A,1,1);self.grant(B,1,1)
  self.log(A,CLIENT,'a');self.log(B,CLIENT,'b')
  self.assertEqual(self.read(A,CLIENT),[('a',)]);self.assertEqual(self.read(B,CLIENT),[('b',)])
  self.assertEqual(self.read(A,'unknown-client'),[]);self.assertEqual(self.log(A,'unknown-client','x'),0)
  self.assertEqual(self.db.execute('SELECT count(*) FROM resource_versions').fetchone()[0],0)
 def test_dedupe_immutable_void(self):
  self.consent(A);self.grant(A,1,1)
  self.assertEqual(self.log(A,CLIENT,'key'),1);self.assertEqual(self.log(A,CLIENT,'key'),0)
  with self.assertRaises(sqlite3.IntegrityError):self.db.execute("UPDATE personal_records SET resource_json='{}' WHERE owner_hash=?",(A,))
  self.db.execute("UPDATE personal_records SET voided_at='now' WHERE owner_hash=? AND resource_id='key'",(A,));self.assertEqual(self.read(A,CLIENT),[])
  with self.assertRaises(sqlite3.IntegrityError):self.db.execute("DELETE FROM personal_records WHERE owner_hash=?",(A,))
  self.assertEqual(self.db.execute('SELECT count(*) FROM personal_records WHERE owner_hash=?',(A,)).fetchone()[0],1)
 def test_withdraw_and_no_legacy_consent(self):
  self.consent(A);self.grant(A,1,1);self.log(A,CLIENT,'a')
  self.db.execute('UPDATE personal_journals SET collection=0 WHERE owner_hash=?',(A,));self.db.execute('UPDATE personal_assistant_grants SET can_read=0,can_write=0 WHERE owner_hash=?',(A,))
  self.assertFalse(self.permitted(A,CLIENT,'read'));self.assertEqual(self.log(A,'','b'),0)
  self.db.execute('UPDATE personal_journals SET collection=1 WHERE owner_hash=?',(A,));self.assertFalse(self.permitted(A,CLIENT,'write'));self.assertFalse(self.permitted(A,CLIENT,'read'))
  self.db.execute("UPDATE personal_journals SET policy_version='old' WHERE owner_hash=?",(A,));self.assertEqual(self.log(A,'','c'),0)
 def test_personal_deletion_isolated_and_restore_fence(self):
  self.consent(A);self.consent(B);self.grant(A,1,1);self.grant(B,1,1);self.log(A,CLIENT,'a');self.log(B,CLIENT,'b')
  self.db.commit();old=sqlite3.connect(':memory:');self.db.backup(old);old.execute('PRAGMA foreign_keys=ON')
  self.ledger.execute("UPDATE authority SET epoch=1,pending=1");self.ledger.execute("INSERT INTO authority_events(epoch,action,owner_hash) VALUES (1,'personal_delete',?)",(A,));self.ledger.execute('INSERT INTO personal_deletions(owner_hash,epoch) VALUES(?,1)',(A,))
  self.db.execute('UPDATE personal_journals SET deleting=1,collection=0 WHERE owner_hash=?',(A,))
  for table in ['personal_assistant_grants','personal_records','personal_audit','personal_journal_keys','personal_journals']:self.db.execute('DELETE FROM '+table+' WHERE owner_hash=?',(A,))
  self.ledger.execute("UPDATE personal_deletions SET active_purged_at='now' WHERE owner_hash=?",(A,));self.db.execute('UPDATE privacy_epoch SET epoch=1');self.ledger.execute('UPDATE authority SET pending=0')
  self.assertEqual(self.read(A,CLIENT),[]);self.assertEqual(self.read(B,CLIENT),[('b',)]);self.assertEqual(self.db.execute('SELECT count(*) FROM personal_journal_keys WHERE owner_hash=?',(A,)).fetchone()[0],0);self.assertEqual(self.db.execute('SELECT count(*) FROM personal_journal_keys WHERE owner_hash=?',(B,)).fetchone()[0],1);self.assertIsNotNone(self.ledger.execute('SELECT 1 FROM personal_deletions WHERE owner_hash=?',(A,)).fetchone())
  self.assertNotEqual(old.execute('SELECT epoch FROM privacy_epoch').fetchone(),self.ledger.execute('SELECT epoch FROM authority').fetchone());self.assertEqual(old.execute('SELECT count(*) FROM personal_records WHERE owner_hash=?',(A,)).fetchone()[0],1)
  self.assertEqual(old.execute('SELECT count(*) FROM personal_journal_keys WHERE owner_hash=?',(A,)).fetchone()[0],1)
  with self.assertRaises(sqlite3.IntegrityError):self.ledger.execute('DELETE FROM personal_deletions WHERE owner_hash=?',(A,))
 def test_plaintext_and_keyless_insert_rejected(self):
  self.consent(A);self.log(A,'','a')
  stored=self.db.execute('SELECT kind,resource_json,request_hash FROM personal_records WHERE owner_hash=?',(A,)).fetchone()
  self.assertEqual(stored[0],'encrypted');self.assertNotIn('Observation',stored[1]);self.assertEqual(len(stored[2]),43)
  with self.assertRaises(sqlite3.IntegrityError):
   self.db.execute('INSERT INTO personal_records(owner_hash,resource_id,idempotency_key,request_hash,effective_at,kind,resource_json) VALUES(?,?,?,?,?,?,?)',(A,'x','x','A'*43,'2026-12-30T00:00:00Z','journal',json.dumps({'id':'x','valueString':'plaintext'})))
  self.db.execute('INSERT INTO personal_journals(owner_hash,collection,policy_version) VALUES(?,1,?)',(B,VERSION))
  with self.assertRaises(sqlite3.IntegrityError): self.log(B,'','b')
  with self.assertRaises(sqlite3.IntegrityError): self.db.execute('DELETE FROM personal_journal_keys WHERE owner_hash=?',(A,))
  with self.assertRaises(sqlite3.IntegrityError): self.db.execute('UPDATE personal_journal_keys SET wrapped_dek=wrapped_dek WHERE owner_hash=?',(A,))
 def test_deletion_followup_immutable(self):
  self.ledger.execute("INSERT INTO authority_events(epoch,action,owner_hash) VALUES (0,'personal_delete',?)",(A,));self.ledger.execute('INSERT INTO personal_deletions(owner_hash,epoch) VALUES(?,0)',(A,))
  self.ledger.execute("INSERT INTO personal_deletion_followups(owner_hash,recipient,due_at) VALUES (?,'chatgpt','tomorrow')",(A,));self.assertIsNone(self.ledger.execute('SELECT completed_at FROM personal_deletion_followups').fetchone()[0])
  with self.assertRaises(sqlite3.IntegrityError):self.ledger.execute('DELETE FROM personal_deletion_followups')
  self.ledger.execute("UPDATE personal_deletion_followups SET completed_at='verified'")
  with self.assertRaises(sqlite3.IntegrityError):self.ledger.execute("UPDATE personal_deletion_followups SET completed_at='different'")
if __name__=='__main__':unittest.main()
