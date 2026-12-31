# AWG recovery procedure — synthetic preview

Never restore a Time Travel bookmark directly into a serving database. Recover an older snapshot into a disposable, disconnected environment. The current authoritative state, including access grants, invitations, opt-outs and audit history, is the sole source of permissions. No old permissions are imported.

## Offline candidate

1. Stop writes and deny access during a planned recovery. Preserve a consistent, current snapshot and the current authorization/deletion state. If either is unavailable, stop; never substitute an older copy of permissions. Obtain explicit authorization for the precise missing record IDs.
2. Retrieve an older backup into an isolated database. Obtain consistent SQLite copies of the current and backup data with the same schema. Neither input may be the live database.
3. Run:

       python3 scripts/recover_synthetic.py CURRENT.db BACKUP.db CANDIDATE.db --authority CURRENT-AUTHORITY.db --fictional-only --approved PATIENT_ID RESOURCE_ID

   This does not mutate either input. It creates a new private candidate from current state and inserts only complete, absent, explicitly approved histories supported by current successful creation and correction audits. A record currently present, voided, stale, mismatched, or lacking audit evidence is refused. Existing grants, invitations, preferences and audit rows are not copied from the backup. Recovery events are appended with the history digest.
4. Validate the candidate in isolation, reconcile the latest authoritative access and deletion decisions, independently review the data diff, and verify denied/revoked access before any cutover. If the current state changed after the snapshot, discard the candidate and repeat. Never restore a candidate that has not passed this gate. Do not bind test recovery candidates to the public Worker.
5. Remove scratch copies securely according to retention policy. Record who approved the recovery, recovered counts, validation outcomes and deletion.

Run `python3 tests/recovery_test.py` for synthetic regression checks. The utility is intentionally offline, not a live service endpoint or an automated production cutover tool. The synthetic pilot has a separate authority database. The private API fails closed if its current generation is pending, absent, or does not match the clinical snapshot. Never rewind that authority together with the record store. Never clear a pending fence or manually bump a snapshot generation to bypass it. Reconcile the interrupted operation using current authoritative grants and deletion decisions before restoring service; if uncertain, leave access blocked. Production still requires independently durable offsite authority continuity, restricted operator roles, coordinated incident response and a tested cutover. If that authority is unavailable, no data is served. This procedure does not authorize handling real health records.
