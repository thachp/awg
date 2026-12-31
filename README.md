# AWG — A Wellness Guide

Patient-owned chronic condition tracking with FHIR R4-compatible records, a web dashboard and MCP tools.

See [the product specification](docs/PRODUCT.md).

## Development preview

AWG runs as a Rust WebAssembly Worker with a React/TypeScript frontend. **Fictional samples only.** The public demo is read-only; signed-in accounts can create an isolated fictional workspace, add fixed samples, and review audit activity. Real health records, actual text/file imports, real-patient caregivers, and external report sharing are disabled until security, privacy, hosting and legal readiness is established. This is not a HIPAA-compliance claim.

- Public dashboard: /dashboard
- Public MCP demo: POST /mcp/demo (no authentication)
- Authenticated MCP pilot: POST /mcp (OAuth with PKCE; fictional data only)
- OAuth protected resource metadata: /.well-known/oauth-protected-resource/mcp
- Private sample tools: get_my_test_records, log_sample_event, log_test_symptom, log_test_vital, log_test_condition, log_test_medication, log_test_daily_event, preview_test_import, commit_test_import, import_test_journal, get_test_report. Create a workspace from the dashboard, call a tool to request access, then approve the identified assistant on the dashboard. Revocation blocks future tool calls.
- Backend D1 database: a separate synthetic-only database with migrations in migrations/. Resources and audit entries are immutable.

Clerk verifies account identity; Rust checks the token signature, issuer, expiry, token type, audience, and account or OAuth client identity as applicable. Each private operation is scoped to the authenticated account and explicit per-client grant. The ChatGPT OAuth client and signed-in grant flow have been verified using fictional data. Other clients require testing.

Run cargo test and python3 tests/schema_test.py. Build the frontend with cd web && npm ci && npm run build, then build the Worker using Rustup stable and worker-build --release. Compiled assets are embedded in the Rust Worker.

Configure VITE_CLERK_PUBLISHABLE_KEY in the ignored web/.env.production.local for the live Clerk production instance. Keep development credentials separately in web/.env.local. Never publish secret keys or health records. Do not bind Wilhelmina resources to AWG. The production issuer uses publicly available JWKS; no Clerk secret is embedded in the Worker.

The historical import uses a built-in fictional journal. Preview excludes rows with missing timestamps or unknown kinds, detects existing fixture IDs, and requires explicit owner approval on the dashboard before commit, unless validated auto-import is enabled. It defaults on for the fictional preview only, explicit opt-out is preserved and enforced at commit time, and settings changes are audited. Repeated commits or reimports cannot duplicate fixture records. This is not yet a general text/CSV ingestion service.

The fictional tracker dashboard supports account-specific visible tracker preferences, numeric trends based on stored observations, and a private printable care report with the included event timeline and data-limit caveats. The messy import fixture normalizes recognized units, flags invalid timestamps and conflicting readings, skips duplicate source rows, and is separate from the basic fixture. General real-data imports and external report sharing remain disabled.

Data-control pilot: correct or void a fictional record using optimistic version checks and immutable revisions. Private exports provide an active FHIR Bundle, CSV of every version, and a JSON history. Owner-bound, 24-hour one-time test invitation codes must be accepted by the specified signed-in test account; caregiver access is read-only on the web, revocable, and not available through MCP. No invitation email or external report is sent.

Recovery: use the offline [selective recovery procedure](docs/RECOVERY.md) and `python3 tests/recovery_test.py` with fictional snapshots. Never rewind a serving database or import historical access grants. Production remains gated pending independent authorization/deletion continuity and privacy review.

Privacy operations: the fictional pilot has an independent AWG_PRIVACY D1 binding initialized from ledger_migrations/, with privacy_epoch in the separate patient store. Never rewind the authority with a patient snapshot. See [privacy and deletion operations](docs/PRIVACY-OPERATIONS.md). Run `python3 tests/privacy_test.py`, `python3 tests/purge_test.py` and `python3 tests/recovery_test.py` before recovery changes.

The fictional assistant approval screen separates read, log, import, correction/void and export permissions. New approvals default to read/log only; advanced capabilities require explicit toggles. Authorization generations and permission audit events protect against restoration of stale consent. The runtime uses platform Web Crypto RS256 with strict token claims validation, plus approximate per-edge and account rate budgets (not strict global quotas).

## Personal journal (release-gated)

The isolated personal journal has a separate owner-scoped schema, patient-reported FHIR records, versioned explicit adult self-collection consent, and separate ChatGPT read/write permission. It never mixes fictional and personal records. The existing synthetic endpoint behavior is unchanged. The Worker defaults to **disabled** unless `AWG_PERSONAL_MODE` is explicitly configured; the value `test` restricts the new routes/tools to explicit comma-separated `AWG_PERSONAL_TEST_OWNERS` and stores only an isolated fixed fictional integration fixture; test scope never shares a real journal identity. `enabled` is a public self-service release requiring production privacy/terms review, vendor suitability, operational readiness, and verified authorization/deletion/recovery checks. Do not enable simply because the implementation compiles. Actual health data must not be submitted through fictional tools.

The personal journal uses `/api/personal` (Clerk session, server-authenticated) and the two separate personal MCP tools (only literal verified ChatGPT OAuth client `https://chatgpt.com/oauth/client.json`). Deletion of a personal journal uses a separate independent ledger tombstone; the synthetic workspace deletion does not delete the personal journal. No caregiver sharing or automatic historical import is enabled for personal records. Backup expiry remains a separate verification. Do not export a database containing real records through the fictional recovery tooling. See the supplemental [personal privacy notice](https://awg.dev/personal-privacy).
