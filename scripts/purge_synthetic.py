"""Build an isolated candidate after explicitly requested fictional-workspace deletion.

Never mutates the source or authority. Never claims backup deletion.
"""
from contextlib import closing
import argparse, hashlib, json, os, sqlite3
from pathlib import Path
from recover_synthetic import open_read, reject_personal

def purge(current,authority,output,patient):
    current,authority,output=map(lambda p:Path(p).resolve(),(current,authority,output))
    if len({current,authority,output})!=3 or output.exists():raise ValueError("Separate new output required")
    with closing(open_read(current)) as cur,closing(open_read(authority)) as ledger:
        for db in (cur,ledger):
            db.execute("PRAGMA query_only=ON");db.execute("BEGIN")
            if db.execute("PRAGMA integrity_check").fetchone()!=("ok",):raise ValueError("Corrupt input")
        reject_personal(cur)
        a=ledger.execute("SELECT epoch FROM authority WHERE singleton=1 AND pending=0").fetchone()
        if not a or a!=cur.execute("SELECT epoch FROM privacy_epoch WHERE singleton=1").fetchone():raise ValueError("Authority mismatch")
        owner=cur.execute("SELECT owner_subject FROM patients WHERE id=? AND mode='synthetic'",(patient,)).fetchone()
        if not owner:raise ValueError("Unknown fictional workspace")
        h=hashlib.sha256(("awg-privacy-v1:"+owner[0]).encode()).hexdigest()
        if ledger.execute("SELECT 1 FROM deletion_requests WHERE patient_id=? AND owner_hash=?",(patient,h)).fetchone() is None:raise ValueError("No authorized deletion")
        for table in ("patient_grants","agent_grants"):
            if cur.execute(f"SELECT 1 FROM {table} WHERE patient_id=? AND (revoked_at IS NULL OR can_read=1 OR can_record=1)",(patient,)).fetchone():raise ValueError("Workspace still accessible")
        if cur.execute("SELECT 1 FROM caregiver_invites WHERE patient_id=? AND status!='revoked'",(patient,)).fetchone():raise ValueError("Invitation not revoked")
        fd=os.open(output,os.O_CREAT|os.O_EXCL|os.O_RDWR,0o600);os.close(fd)
        try:
            with closing(sqlite3.connect(output)) as dst:
                cur.backup(dst)
                dst.execute("PRAGMA foreign_keys=ON")
                # Preserve other rows and recreate immutable triggers. Only the new, offline candidate is touched.
                triggers=dst.execute("SELECT name,sql FROM sqlite_master WHERE type='trigger'").fetchall()
                tables=[r[0] for r in dst.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")]
                quote=lambda x:'"'+x.replace('"','""')+'"'
                dst.execute("BEGIN IMMEDIATE")
                for name,_ in triggers:dst.execute("DROP TRIGGER "+quote(name))
                counts={}
                for table in tables:
                    if table=="patients":continue
                    columns=[r[1] for r in dst.execute("PRAGMA table_info("+quote(table)+")")]
                    if "patient_id" in columns:
                        counts[table]=dst.execute("DELETE FROM "+quote(table)+" WHERE patient_id=?",(patient,)).rowcount
                counts["patients"]=dst.execute("DELETE FROM patients WHERE id=?",(patient,)).rowcount
                if dst.execute("PRAGMA foreign_key_check").fetchone():raise ValueError("Unrecognized dependency")
                for _,sql in triggers:dst.execute(sql)
                dst.commit()
                # Reclaim deleted pages in the candidate only. Backups remain separately governed.
                dst.execute("VACUUM")
                if dst.execute("PRAGMA integrity_check").fetchone()!=("ok",):raise ValueError("Candidate integrity error")
        except BaseException:
            output.unlink(missing_ok=True);raise
    return {"candidate_only":True,"deleted_rows":sum(counts.values()),"backup_deletion_verified":False}
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("current");p.add_argument("authority");p.add_argument("output")
    p.add_argument("--fictional-only",required=True,action="store_true");p.add_argument("--confirmed-patient",required=True)
    a=p.parse_args();print(json.dumps(purge(a.current,a.authority,a.output,a.confirmed_patient)))
