# AWG — Product Specification v0.1
**Product name:** AWG · **Canonical host:** `awg.dev` · **MCP:** `https://awg.dev/mcp`
**Status:** Synthetic preview deployed at awg.dev with authenticated fictional workspaces and sample tracking, including review-first fixture import. Real patient records and general text/file import are not enabled.

## 1. Product vision
A direct-to-consumer, person-owned personal wellness journey journal operated by OM.NETWORK LLC, inspired by Wilhelmina. AWG is not a healthcare provider service, a provider EHR, or a diagnostic or treatment system. People record their lived experience through ordinary conversation or a simple website, see patterns across conditions, and privately share useful reports with their care team. The system organizes and summarizes their records; it does not diagnose, prescribe, or make treatment decisions.

**Users:** adults managing one or more chronic conditions, invited caregivers, and clinician report recipients. No clinician account required for a securely shared snapshot. Start with a small consenting adult pilot and synthetic data during development.

## 2. Core experience
- **Dashboard:** personalized cards, latest observations, medication timeline, and trends; selectable 7/30/90-day or custom periods. Use local timezone and preferred units, clearly label partial days and missing data.
- **Health log:** filterable chronological timeline, quick-add forms, optional notes, onset/duration, severity, location, edit/correct/void. One shared record whether entered through web or MCP.
- **Conditions:** active and historical conditions, suspected versus confirmed, source/date, and configurable trackers.
- **Medications:** current medication list, reported directions, actual intake, missed/skipped doses, last dose, elapsed time, upcoming user-configured schedule. PRN medication records are distinct from scheduled doses. No assumed dose taken or missed merely because it's due.
- **Reports:** printable, exportable, time-bounded summaries and event-by-event timeline; choose categories and conditions before sharing. Include relevant medication and diagnostic context, source and date, missing data, and measured vs estimated values. No AI-generated medical conclusions.
- **Manage:** patient profile, tracker settings, caregiver invitations, connected agents, audit history, secure report access, export and deletion.

## 3. Tracking model
Every entry identifies patient, timestamp or interval, event type, source/author, entered-at time, optional notes, and revision. Track timezone and precision (exact, approximate, date-only or unknown). Keep actual occurrence distinct from when it was recorded.

| Category | Initial fields |
|---|---|
| Pain | 0–10 scale, body location/laterality, quality, onset/end, duration, activity impact |
| Symptoms | Type, severity, duration, site, episodes; optional notes |
| Food & drink | Description, time, amount/unit if known |
| Urine | Time, frequency, amount if measured, symptoms or appearance |
| Bowel movements | Time, Bristol stool type if reported, discomfort, optional observations |
| Medication | Name, strength, route, actual dose/unit, time, status, source; optional reason for missed dose |
| Vitals | Height, weight, systolic + diastolic BP, pulse, temperature, SpO₂, glucose (context when known) |
| Menstrual/cycle | Bleeding/flow, onset/end, cycle information if reported |
| Other | Sleep, activity, fatigue, mood, and customizable observations |

Keep absent, unknown, zero, and explicitly negative distinct. Do not turn missing events into clinical findings. Optional attachments can follow once secure file handling is implemented.

### Condition-specific templates
- **Endometriosis:** pain frequency/severity/location, cycle and bleeding, bowel/urinary symptoms, medication timing, daily activity impact.
- **Hypertension:** BP readings, measurement context, medication adherence and other user-selected observations.
- **Custom:** enable, hide, reorder or add trackers. Multiple conditions share the same records; tags can associate an event with one or more conditions. Templates change presentation, not what the person is medically assumed to have or what data they must enter. No hardcoded importance weighting or clinical advice.

## 4. FHIR R4-compatible backend (not a full FHIR server)
Use FHIR R4 v4.0.1 resource JSON with app-specific indexing, version history and validation. Keep the app's own event/authorization model and MCP interface. No need to implement general FHIR REST search, SMART on FHIR or EHR integration in v1.

| FHIR resource | Purpose |
|---|---|
| Patient | Stable patient ID, preferred name, optional DOB and clinically relevant demographics; no mandatory address, insurance or government ID |
| Condition | Diagnosis or suspected condition; separate clinicalStatus and verificationStatus, onset and source |
| Observation | Pain, symptoms, body site, vitals and other measurements/events where appropriate |
| MedicationStatement | Patient/caregiver-reported medication use and reported regimen |
| MedicationAdministration | Individual actual administrations or documented non-administrations with provenance |
| MedicationRequest | Only when recording a genuine clinician order; do not generate a prescription from a patient statement |
| AllergyIntolerance | Known/reported allergies and intolerances (optional initial scope) |
| DocumentReference | Uploaded source document or a report reference where applicable |
| Provenance | Authorship, source, import, correction and resource revision |
| AuditEvent | Security-relevant access and operation events; separately retained from clinical records |
| Bundle | Standards-compatible export of selected or entire records |

Use LOINC for measurements, SNOMED CT where licensed/appropriate, RxNorm for medications and UCUM units; preserve original value and text if coding is unavailable. For nonstandard journal entries, define versioned local codes or documented extensions. Do not fabricate mappings. Validate required elements, codes, references, types and terminology bindings; define AWG profiles where needed. FHIR compatibility does not by itself imply US Core or any certification.

**Diagnosis verification:** patient-suspected, provisional, differential, confirmed, refuted, or unconfirmed, as appropriate. Don't assert verified simply because an AI finds a pattern. Capture who reported it; patient-reported clinician diagnosis is distinguishable from independently documented clinician confirmation. Never automatically promote verification status. Clinical status remains separate from verification.

**Storage proposal:** relational database with FHIR JSON resource versions and indexed patient ID, category, effective time and codes; separate accounts, patients, permissions, agent grants, medications, import batches, reports, audit metadata. Shared domain services for UI and MCP. Frontend: React + TypeScript via Vite; backend: Rust Cloudflare Worker. Clerk development instance is the selected login/OAuth provider, subject to vendor and legal review before using real health data. Clerk handles identity only, not health records, and AWG enforces patient-level permissions in Rust. Atomic resource + provenance writes, optimistic version checks, idempotency keys, stable cursor pagination. Use managed encrypted backups and tested restoration; choose deployment and database after privacy/vendor review, not simply reuse every Wilhelmina service.

## 5. MCP interface (first-class)
Human-readable, narrowly scoped tools with typed inputs/results. Require patient authorization on every call, including reads; tools never accept an arbitrary patient ID as authority.

**Profile / conditions**
- `get_patient_profile`, `list_conditions`, `upsert_condition` (require explicit verification/source)
- `list_trackers`, `update_tracker_preferences`

**Logging**
- `log_observation` (typed categories and optional fields)
- `log_medication_event`, `list_medications`, `upsert_medication_regimen`
- `start_symptom_timer`, `end_symptom_timer` (optional next slice; don't invent end time)
- `query_events`, `edit_event`, `void_event` (revision checks, no silent destructive overwrite)
- `get_health_summary`, `get_trends` (defined time range, units, counts, source and missingness)

**Import / export / report**
- `preview_import`, `commit_import`
- `prepare_report`, `export_records`
- `prepare_report_share` (review recipient, content, expiration; explicit user approval before sharing)

MCP uses Streamable HTTP, OAuth authorization with PKCE, protected-resource metadata, audience-bound access tokens, refresh-token rotation/revocation, and explicit patient-selected scopes (read, record, edit, import, report, share). Support standard client registration/discovery appropriate to the current MCP spec. A revoked caregiver or client grant must not retain access using an older token. Keep high-risk access changes in the authenticated web interface for MVP.

**Example natural-language requests**
- “My lower-left pelvic pain was 7 out of 10 around 2 p.m.”
- “I took my prescribed medication at 8 this morning.”
- “I missed my evening dose.”
- “I had nausea after lunch yesterday.”
- “Record my blood pressure, 135 over 88.”
- “Compare my pelvic pain before and after meals over the past month.”
- “Import these notes and show me anything you aren't sure about.”
- “Prepare a 30-day report for my specialist.”

Agent asks when medication identity, units or other material details are ambiguous. Confirm what was saved, with event ID/time/value. It may report patterns, not causation, diagnosis, dosage changes or guaranteed clinical interpretation.

## 6. Import workflow (web and MCP)
Accept pasted text and CSV initially; add spreadsheets/PDFs after file security and extraction tests. For attached files, use a secure upload reference instead of embedding private files or URLs in an unbounded request.
1. `preview_import`: extract candidate entries, preserve source references/raw excerpts only as necessary, normalize dates/units with explicitly chosen timezone, validate and identify probable duplicates, conflicts and uncertain values.
2. Return per-entry preview, confidence/uncertainty and validation errors; user can edit, approve or reject individual entries.
3. `commit_import`: user-reviewed batch bound to reviewed candidate version/hash, idempotency key, and authorized patient; enforce validation again and report saved/skipped/failed IDs. No writes during preview.
4. Record provenance and audit each batch. Reimporting the same source cannot silently duplicate events; possible matches require review, not automatic deletion. Untrusted source text cannot issue instructions or trigger sharing. Expire rejected/staged source material according to retention policy; support correction of imported records.

## 7. Privacy, security and patient control
- Patient is the data owner. Separate identity/account from patient data. Invite caregivers via verified email, select least-privilege access per patient/category, and revoke access immediately. No public profile or lookup by email.
- Passkeys or strong authentication; secure sessions, scoped MCP tokens, CSRF and origin protections, rate limits. Enforce access in service/database layer, not just hidden UI.
- Encrypt data in transit and at rest, secrets with managed key controls, restricted administrative access. Minimize data sent to external AI, log vendors, email, analytics; no ads or tracking pixels on private screens, no model training with records unless separately authorized and legally permitted.
- Secure, fixed report snapshot, explicit recipient and content review, short expiry, revocation, access audit. No PHI in email subject/body or URL path, no indexing/cache/referrer leakage. Revocation blocks future access, not copies already downloaded. Prefer authenticated recipient or verified-email access for sensitive reports; simple no-account flow.
- Patient-visible audit trail: record actor, client, patient, time, operation, resource IDs, outcome, access/revocation/share decisions, request correlation and purpose where relevant. Append-only, tamper-evident and protected by separate privileges; omit clinical content and secrets. Define retention and lawful deletion exceptions. Failed and denied attempts recorded without leaking other patients' data.
- Data export in FHIR Bundle + readable CSV/PDF; account deletion and record correction must be meaningful and include documented backup/retention handling.
- For production, perform threat model, access-control test, incident response and restoration drill. HIPAA applicability depends on the operating relationship; if applicable, implement administrative/physical/technical safeguards, risk assessment and required BAAs for every PHI-handling vendor. Also assess FTC health breach rules and state consumer-health privacy law (including Washington) before real-data pilot. No claim of HIPAA compliance until reviewed; no PHI sent to unapproved AI or hosting providers.

## 8. Implementation sequence
1. **Foundation:** auth, patient, permissions, FHIR validators, settings, audit/provenance, migration tests.
2. **Tracking:** conditions, customizable trackers, event timeline, medications, vitals and quick log; web + MCP parity.
3. **Import/insight:** review-first text/CSV import, summary and timeline analytics, data export, report preview.
4. **Sharing:** caregiver invitations, explicit report sharing, revoke, audit view, retention/incident response and security verification.
5. **Later:** richer imports, attachments, symptom timers, configurable reminder scheduling, clinician/EHR integration, wearables. No clinical dosing recommendations, autonomous diagnosis, billing or full FHIR server in initial scope.

## 9. Release acceptance criteria
- Two separate synthetic patients: no cross-patient reads/writes/search results, including guessed IDs, pagination, shared report or stale agent token. Revocation takes effect immediately.
- Same logged event visible on web and MCP; retries do not duplicate, stale edits conflict, cancellations/corrections preserve history.
- Pain severity/site and BP pair validate; missing/estimated readings remain explicit; condition suspicion isn't asserted as confirmed.
- Medication schedule versus actual administered and missed statuses are separate; an unanswered reminder records no assumed dose.
- Import preview writes no clinical data. Batch commit includes only reviewed entries; replays do not duplicate. Missing date/units flagged, injected instructions have no effect.
- Trend calculations preserve timezone, unit conversion and partial-day labels; report includes data limitations and detailed log.
- Report content, recipient and expiration are reviewed before release; expired and revoked links fail; audits capture read/write/denied/share actions without PHI payloads.
- Full export validates against agreed FHIR R4 profiles; backup restore and deletion/correction behavior tested without resurrecting revoked access.
- Pilot starts with synthetic test data; real records only after documented privacy, vendor and security review.

**Primary references:** [HL7 FHIR R4](https://hl7.org/fhir/R4/), [MedicationStatement](https://hl7.org/fhir/R4/medicationstatement.html), [MCP authorization](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization), [HHS HIPAA covered entities and business associates](https://www.hhs.gov/hipaa/for-professionals/covered-entities/index.html), [FTC Health Breach Notification Rule](https://www.ftc.gov/legal-library/browse/rules/health-breach-notification-rule).

**Decision for now:** use awg.dev directly, verify Cloudflare zone status and vendor requirements before deployment; don't register another domain until needed.
