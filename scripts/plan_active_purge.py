"""Generate an atomic, operator-only synthetic purge batch; never executes it.

An operator must independently verify a current ledger deletion request and reserve
the next privacy generation before running this batch. The ledger remains pending
until the primary has passed complete read-back verification.
"""
import argparse, hashlib, json, pathlib, re
ROOT=pathlib.Path(__file__).parents[1]
TABLES=('resource_versions','audit_events','agent_access_events','agent_scope_events',
        'agent_grants','record_control_events','caregiver_events','caregiver_invites',
        'import_events','import_batches','import_setting_events','patient_import_settings',
        'tracker_preference_events','tracker_preferences','disclosure_events','patient_grants')

def plan(patient,actor,epoch):
    if not re.fullmatch(r'[a-f0-9]{32}',patient) or not re.fullmatch(r'user_[A-Za-z0-9_]{1,120}',actor) or not isinstance(epoch,int) or epoch<0:
        raise ValueError("Explicit fictional workspace and current generation required")
    # Exact migration-defined immutable delete triggers. No UPDATE triggers are removed.
    triggers=[]
    for file in sorted((ROOT/'migrations').glob('*.sql')):
        for statement,name,table in re.findall(r"(CREATE TRIGGER (\w+) BEFORE DELETE ON (\w+) BEGIN SELECT RAISE\(ABORT,'[^']+'\); END;)",file.read_text()):
            if table in TABLES:triggers.append((name,statement))
    if len(triggers)!=10:raise ValueError("Unexpected immutable trigger schema; stop")
    p,e=patient,str(epoch)
    h=hashlib.sha256(("awg-privacy-v1:"+actor).encode()).hexdigest()
    def q(sql,*params):return {"sql":sql,"params":list(params)}
    sentinel="awg_operator_purge_guard"
    batch=[
        q(f"CREATE TABLE {sentinel}(ok INTEGER CHECK(ok=1))"),
        q(f"""INSERT INTO {sentinel} SELECT CASE WHEN
            EXISTS(SELECT 1 FROM patients WHERE id=?1 AND owner_subject=?2 AND mode='synthetic')
            AND (SELECT epoch FROM privacy_epoch WHERE singleton=1)=CAST(?3 AS INTEGER)
            AND NOT EXISTS(SELECT 1 FROM patient_grants WHERE patient_id=?1 AND (revoked_at IS NULL OR can_read=1 OR can_record=1))
            AND NOT EXISTS(SELECT 1 FROM agent_grants WHERE patient_id=?1 AND (revoked_at IS NULL OR can_read=1 OR can_record=1))
            AND NOT EXISTS(SELECT 1 FROM caregiver_invites WHERE patient_id=?1 AND status!='revoked')
            THEN 1 ELSE 0 END""",p,actor,e),
    ]
    batch += [q("DROP TRIGGER "+name) for name,_ in triggers]
    batch += [q("DELETE FROM "+table+" WHERE patient_id=?1",p) for table in TABLES]
    batch += [q("DELETE FROM consumer_consents WHERE owner_hash=?1",h),q("DELETE FROM patients WHERE id=?1 AND owner_subject=?2 AND mode='synthetic'",p,actor)]
    batch += [q(stmt) for _,stmt in triggers]
    batch += [
        q("UPDATE privacy_epoch SET epoch=CAST(?2 AS INTEGER) WHERE singleton=1 AND epoch=CAST(?1 AS INTEGER)",e,str(epoch+1)),
        q(f"INSERT INTO {sentinel} SELECT CASE WHEN (SELECT epoch FROM privacy_epoch WHERE singleton=1)=CAST(?2 AS INTEGER) AND NOT EXISTS(SELECT 1 FROM patients WHERE id=?1) THEN 1 ELSE 0 END",p,str(epoch+1)),
        q(f"DROP TABLE {sentinel}"),
    ]
    return batch
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--fictional-only",action="store_true",required=True)
    p.add_argument("--patient",required=True);p.add_argument("--actor",required=True);p.add_argument("--epoch",type=int,required=True)
    a=p.parse_args();print(json.dumps({"batch":plan(a.patient,a.actor,a.epoch)}))
