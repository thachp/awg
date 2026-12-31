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

## Active-storage purge operator procedure (synthetic only)

The active-store purge was independently tested against an isolated fictional fixture. The plan generator is deliberately not a public API, not a scheduled destructive job, and never executes commands itself.

1. Verify the exact workspace and owner against the independent current deletion request. Inspect only required metadata and counts. Require no active patient/assistant permissions or outstanding invitations. Verify the current main marker matches the independent ready generation and no prior completion exists.
2. Reserve the next authority generation using a guarded atomic compare-and-set; its pending state suspends private access. Record the operation in the independent authority event history. Preserve the current authorization state and confirm the targeted workspace is synthetic.
3. Generate the exact parameterized D1 batch using:

       python3 scripts/plan_active_purge.py --fictional-only --patient PATIENT_ID --actor OWNER_SUBJECT --epoch CURRENT_GENERATION

   Execute only as a single atomic D1 batch in the intended AWG database after checking the current schema. The guard fails on mismatched ownership, generation or active permissions. The batch deletes only the approved workspace rows, restores immutable delete triggers within the same transaction, and advances the data marker. Never execute statements separately. No ordinary user or MCP caller has access to this process.
4. Verify absence of target patient, records, grants, disclosure rows and workspace audit payloads, preservation of unrelated data and trigger integrity, and the advanced marker. If a failure or ambiguous response occurs, do not clear the authority fence without reconciliation.
5. Record active purge completed only after verified readback, then release the pending authority fence. For a Workers Paid 30-day Time Travel window, use a conservative next verification date at least 31 days after active purge; check recovery availability without restoring the serving store. Verify any other provider copies, exported files and processor obligations separately. Time Travel inaccessibility alone is not proof of physical destruction of all copies.
6. Minimal pseudonymous consent and deletion evidence remains separate from health records to prevent resurrection and document the request. Define its lawful retention before actual-data deployment.

## Direct-to-consumer vendor and policy gate

OM.NETWORK LLC operates AWG as a consumer personal wellness journal, not a healthcare provider service. The public preview includes a separate consumer health-data policy and contact privacy@awg.dev. Its account-specific collection and sharing decisions are separately versioned, withdrawable and audited. The privacy access report lists stored fictional records, recorded disclosures, and consent history. Historical recipient identifiers are not complete legal contact records; provide a verified rights process and full recipient/contact inventory before real use. Old synthetic test permissions are not represented as prospective real-data consent.

For this intended model, [HHS explains](https://www.hhs.gov/hipaa/for-professionals/faq/does-hipaa-require-a-covered-entity-to-enter-into-a-business-associate-agreement.html) that an independently selected app not working on behalf of a covered entity generally does not need a business associate agreement with that entity. This is not a determination that AWG is exempt from all health privacy laws. Review actual data flows, launch jurisdictions and contractual roles before real-data launch.

- Cloudflare lists a DPA incorporated in self-serve terms; review the applicable [US privacy guidance](https://www.cloudflare.com/trust-hub/us-privacy-compliance/) and confirm Workers/D1, processor instructions, access, deletion and incident-notice coverage for this deployment.
- Clerk's [DPA](https://clerk.com/legal/dpa) and [standard terms](https://clerk.com/legal/standard-terms) require review; keep actual health information out of identity metadata. Use a separate production instance with verified email, MFA, recovery and provider controls.
- Review client-specific terms, recipient/contact identification, data retention and withdrawal/deletion handling before allowing actual health entries through MCP. Personal AI clients may retain content or use it for training depending on settings. [OpenAI connected-app guidance](https://help.openai.com/en/articles/11487775-connected-apps-in-chatgpt) is one example. Do not treat OAuth approval alone as an adequate processor agreement or absolute deletion guarantee.
- Confirm legal operator, launch markets, privacy contact delivery, appropriate privacy notices and permissions, and access/deletion/appeal workflows with qualified counsel. Do not buy Enterprise products solely on the assumption that all personal wellness applications are subject to HIPAA.
