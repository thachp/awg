# Privacy operations — synthetic pilot only

## Deletion

The owner may request deletion of their fictional workspace after typing a confirmation in the dashboard. The independent authority records a permanent, pseudonymous tombstone first; the primary store revokes all workspace and assistant grants and invitations. The private API blocks the deleted owner from reopening or recreating that workspace. A restored primary with an older generation is not served. A pending mutation fails closed. This is access suspension and a deletion request, not proof of physical deletion.

The purge process requires service access to be closed and authoritative snapshots preserved. An explicit confirmed workspace ID and matching independent deletion request are mandatory. Build an isolated candidate:

    python3 scripts/purge_synthetic.py CURRENT.db CURRENT-AUTHORITY.db CANDIDATE.db --fictional-only --confirmed-patient PATIENT_ID

The candidate preserves unrelated workspaces, removes the confirmed workspace's clinical rows and associated workspace data, restores immutable triggers and compacts deleted pages. Current and authority inputs are never modified. Verify owner, caregiver and assistant denial, no patient rows remaining, unrelated records unchanged, and candidate integrity before considering cutover. Production cutover is not automated and requires an operator approval, independent authority reconciliation, service isolation and a rollback strategy that cannot revive deleted records. Never mark active purge complete based on a candidate alone.

## Retention and backups

- The development preview must not contain actual health data. Users may request workspace deletion from the dashboard. Maintain records only for the preview purpose; a production retention schedule must be approved before enabling real data.
- Keep the minimum pseudonymous deletion evidence and authorization events separately from patient payloads. Do not put medical data, identity provider tokens or raw clinical content in operational logs.
- A successful active-storage purge and backup expiry are distinct milestones. No automatic claim of either is permitted. A production process must inventory all copies and providers, record actual purge time, establish the provider-specific backup expiry, and verify expiration. D1 documents a 30-day Time Travel window for Workers Paid and 7 days for Workers Free; restoring does not erase older bookmarks. These are recovery windows, not proof of provider-wide deletion. Establish the actual last recoverable copy, include exports and other processors, and verify disposal. See [D1 Time Travel](https://developers.cloudflare.com/d1/reference/time-travel/).
- Preserve deletion tombstones through the full recovery horizon and longer as necessary to prevent resurrection; do not restore older authority state. Restrict operator access and protect an independent immutable copy. If current authority is unavailable, suspend private access.

## Deadline and consent planning

Where Washington's My Health My Data Act applies, [RCW 19.373.040](https://app.leg.wa.gov/rcw/default.aspx?cite=19.373.040) generally requires responding to authenticated consumer rights requests within 45 days, subject to the statute's conditions and extensions; backup deletion delay may not exceed six months from authentication. Do not treat those limits as a default retention policy. Plan verification and processor notification promptly, with counsel reviewing applicable requirements, exceptions and appeal handling. [RCW 19.373.030](https://app.leg.wa.gov/rcw/default.aspx?cite=19.373.030) addresses collection/sharing consent. No real-data collection or sharing may be enabled before appropriate disclosures and consent are in place.

## Incident response

1. Disable private API access and new assistant grants if an authorization inconsistency, suspected disclosure or integrity failure occurs. Preserve the independent authority and current evidence. Do not restore an older database into service.
2. Record discovery time, incident owner, systems, affected scope, evidence and containment. Do not include raw health payloads or tokens in incident tickets. Restrict evidence to the incident team.
3. Revoke affected grants and credentials as appropriate; assess whether records were actually accessed or disclosed. Test isolation and recovery in a separate environment; never clear a pending privacy fence blindly.
4. Consult the designated privacy/legal lead to determine applicable notices and deadlines, including the [FTC Health Breach Notification Rule](https://www.ftc.gov/business-guidance/resources/health-breach-notification-rule-basics-business) and HIPAA if applicable. Confirm contractual provider notice and contact channels before launch; no notification is sent on the basis of an unverified incident.
5. Record recovery verification, residual risk, and corrective actions. Restore normal access only with authorized sign-off.

## Production launch gate

The synthetic pilot does not authorize real health records. Before production: establish controller/operator and support contact; determine which health privacy laws apply to the intended use; approve collection and sharing consent, privacy notices, individual rights and retention processes; confirm hosting/identity/AI vendor contractual scope; use a separate production environment; verify deletion of active and backup copies, independent authorization continuity and production recovery; test and review security controls and incident response. No HIPAA compliance or independent penetration-test claim is made.

References: [HHS cloud guidance](https://www.hhs.gov/hipaa/for-professionals/special-topics/health-information-technology/cloud-computing/index.html), [FTC health app guidance](https://www.ftc.gov/business-guidance/resources/mobile-health-apps-interactive-tool), [Washington consumer health privacy](https://www.atg.wa.gov/protecting-washingtonians-personal-health-data-and-privacy).
