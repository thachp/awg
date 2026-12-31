-- New personal health payloads are envelopes only. Existing plaintext is NOT
-- converted or reinterpreted; operator must check zero legacy rows before a
-- real-data release or arrange a separately authorized migration.
CREATE TABLE personal_journal_keys (
 owner_hash TEXT PRIMARY KEY REFERENCES personal_journals(owner_hash),
 wrapped_dek TEXT NOT NULL CHECK(json_valid(wrapped_dek) AND coalesce(json_type(wrapped_dek,'$.v'),'')='text' AND coalesce(json_type(wrapped_dek,'$.nonce'),'')='text' AND coalesce(json_type(wrapped_dek,'$.ct'),'')='text')
);
CREATE TRIGGER personal_key_no_delete BEFORE DELETE ON personal_journal_keys WHEN NOT EXISTS(SELECT 1 FROM personal_journals WHERE owner_hash=old.owner_hash AND deleting=1) BEGIN SELECT RAISE(ABORT,'personal key purge requires deletion'); END;
CREATE TRIGGER personal_key_no_update BEFORE UPDATE ON personal_journal_keys BEGIN SELECT RAISE(ABORT,'personal key rotation requires reviewed migration'); END;
CREATE TRIGGER personal_record_envelope_insert BEFORE INSERT ON personal_records
 WHEN new.kind!='encrypted' OR length(new.request_hash)!=43
 OR coalesce(json_extract(new.resource_json,'$.schema'),'')!='awg-personal-a256gcm-v1'
 OR coalesce(json_type(new.resource_json,'$.nonce'),'')!='text'
 OR coalesce(json_type(new.resource_json,'$.ct'),'')!='text'
 OR NOT EXISTS(SELECT 1 FROM personal_journal_keys WHERE owner_hash=new.owner_hash)
 BEGIN SELECT RAISE(ABORT,'personal record requires encrypted envelope and journal key'); END;
