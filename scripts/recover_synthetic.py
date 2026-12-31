"""Offline, fail-closed selective AWG recovery. Never rewinds a serving D1 database."""
from contextlib import closing
import argparse
import hashlib
import json
import os
from pathlib import Path
import sqlite3

COLS = ("patient_id", "resource_id", "version", "resource_type", "effective_at",
        "recorded_at", "actor_subject", "operation", "idempotency_key", "resource_json")
COL = ",".join(COLS)

def open_read(path):
    return sqlite3.connect(Path(path).resolve().as_uri() + "?mode=ro", uri=True)

def reject_personal(db):
    if db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='personal_journals'").fetchone() and db.execute("SELECT 1 FROM personal_journals LIMIT 1").fetchone():
        raise ValueError("Personal journals present: do not copy with fictional-only tooling")

def recover(current, backup, output, approved, authority):
    """Copy CURRENT only; recover explicitly allowed histories proven by its audit."""
    current, backup, output = map(lambda p: Path(p).resolve(), (current, backup, output))
    authority=Path(authority).resolve()
    if len({current, backup, output, authority}) != 4 or output.exists() or not approved:
        raise ValueError("Distinct files, new output and explicit approved record IDs required")
    if not current.is_file() or not backup.is_file():
        raise ValueError("Both snapshots must exist")
    with closing(open_read(current)) as cur, closing(open_read(backup)) as old, closing(open_read(authority)) as ledger:
        for db in (cur, old):
            db.execute("PRAGMA query_only=ON")
            db.execute("BEGIN")
            if db.execute("PRAGMA integrity_check").fetchone() != ("ok",):
                raise ValueError("Snapshot corrupt")
            reject_personal(db)
            if db.execute("SELECT count(*) FROM patients WHERE mode!='synthetic'").fetchone()[0]:
                raise ValueError("Fictional data only")
        ledger.execute("PRAGMA query_only=ON")
        ledger.execute("BEGIN")
        a=ledger.execute("SELECT epoch FROM authority WHERE singleton=1 AND pending=0").fetchone()
        if not a or a!=cur.execute("SELECT epoch FROM privacy_epoch WHERE singleton=1").fetchone():
            raise ValueError("Current independent authority is missing, pending or stale")
        rows = []
        for patient, record in sorted(set(approved)):
            # Never recover deleted workspaces or older ownership.
            current_owner = cur.execute("""SELECT p.owner_subject FROM patients p
             JOIN patient_grants g ON g.patient_id=p.id AND g.actor_subject=p.owner_subject
             WHERE p.id=? AND p.mode='synthetic' AND g.role='owner' AND g.can_read=1
             AND g.revoked_at IS NULL""", (patient,)).fetchone()
            old_owner = old.execute("SELECT owner_subject FROM patients WHERE id=? AND mode='synthetic'", (patient,)).fetchone()
            if not current_owner or current_owner != old_owner:
                raise ValueError("Current active ownership not established")
            if ledger.execute("SELECT 1 FROM deletion_requests WHERE patient_id=?", (patient,)).fetchone():
                raise ValueError("Workspace deletion requested; recovery prohibited")
            params = (patient, record)
            if cur.execute("SELECT 1 FROM resource_versions WHERE patient_id=? AND resource_id=?", params).fetchone():
                raise ValueError("Current record/history exists; never overwrite or append old history")
            # Current audit, not old permissions, proves exactly which active versions should exist.
            creates = cur.execute("""SELECT actor_subject FROM audit_events
             WHERE patient_id=? AND resource_id=? AND operation='resource.create' AND outcome='success'""", params).fetchall()
            changes = cur.execute("""SELECT operation,actor_subject FROM record_control_events
             WHERE patient_id=? AND resource_id=? AND operation IN ('correct','void')
             AND outcome='success' ORDER BY id""", params).fetchall()
            versions = old.execute(f"SELECT {COL} FROM resource_versions WHERE patient_id=? AND resource_id=? ORDER BY version", params).fetchall()
            if (len(creates) != 1 or not versions or len(versions) != 1 + len(changes)
                or any(op == 'void' for op, _ in changes)
                or [v[2] for v in versions] != list(range(1,len(versions)+1))
                or [(v[7],v[6]) for v in versions] != [('create',creates[0][0])] + changes):
                raise ValueError("Missing, stale, voided or unproven history; recovery refused")
            for v in versions:
                data=json.loads(v[9])
                if (data.get("id")!=record or data.get("resourceType")!=v[3]
                    or data.get("subject",{}).get("reference")!="Patient/"+patient):
                    raise ValueError("FHIR identity mismatch")
            rows.extend(versions)
        # Rebuild candidate from current snapshot. Backup is read-only and never supplies grants.
        fd=os.open(output,os.O_CREAT|os.O_EXCL|os.O_RDWR,0o600);os.close(fd)
        try:
            with closing(sqlite3.connect(output)) as dst:
                cur.backup(dst)
                dst.execute("PRAGMA foreign_keys=ON")
                dst.execute("BEGIN IMMEDIATE")
                dst.execute("""CREATE TABLE IF NOT EXISTS recovery_events (
                    id INTEGER PRIMARY KEY, patient_id TEXT NOT NULL REFERENCES patients(id),
                    resource_id TEXT NOT NULL, version_count INTEGER NOT NULL, digest TEXT NOT NULL,
                    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')))""")
                dst.execute("""CREATE TRIGGER IF NOT EXISTS recovery_no_update BEFORE UPDATE ON recovery_events BEGIN SELECT RAISE(ABORT,'immutable recovery audit'); END""")
                dst.execute("""CREATE TRIGGER IF NOT EXISTS recovery_no_delete BEFORE DELETE ON recovery_events BEGIN SELECT RAISE(ABORT,'immutable recovery audit'); END""")
                dst.executemany(f"INSERT INTO resource_versions({COL}) VALUES ({','.join('?' for _ in COLS)})", rows)
                for patient,record in sorted(set(approved)):
                    history=[v for v in rows if tuple(v[:2])==(patient,record)]
                    digest=hashlib.sha256(json.dumps(history,separators=(',',':')).encode()).hexdigest()
                    dst.execute("INSERT INTO recovery_events(patient_id,resource_id,version_count,digest) VALUES (?,?,?,?)",(patient,record,len(history),digest))
                if dst.execute("PRAGMA foreign_key_check").fetchone():
                    raise ValueError("Foreign key check failed")
                dst.commit()
        except BaseException:
            output.unlink(missing_ok=True)
            raise
    return {"recovered_records":len(set(approved)),"versions":len(rows),"candidate_only":True}

if __name__ == "__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("current");p.add_argument("backup");p.add_argument("output");p.add_argument("--authority",required=True)
    p.add_argument("--fictional-only",required=True,action="store_true")
    p.add_argument("--approved",required=True,action="append",nargs=2,metavar=("PATIENT","RECORD"))
    a=p.parse_args()
    print(json.dumps(recover(a.current,a.backup,a.output,[tuple(x) for x in a.approved],a.authority)))
