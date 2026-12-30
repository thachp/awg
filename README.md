# AWG — A Wellness Guide

Patient-owned chronic condition tracking with FHIR R4-compatible records, a web dashboard and MCP tools.

See [the product specification](docs/PRODUCT.md).

## Development preview

AWG runs as a Rust WebAssembly Worker with a React/TypeScript frontend. **Fictional samples only.** The public demo is read-only; signed-in development accounts can create an isolated fictional workspace, add fixed samples, and review audit activity. Real health records, imports, caregivers, and sharing are disabled until security, privacy, hosting and legal readiness is established. This is not a HIPAA-compliance claim.

- Public dashboard: /dashboard
- Public MCP demo: POST /mcp/demo (no authentication)
- Authenticated MCP pilot: POST /mcp (OAuth with PKCE; development only)
- OAuth protected resource metadata: /.well-known/oauth-protected-resource/mcp
- Private sample tools: get_my_test_records and log_sample_event. Create a workspace from the dashboard, call a tool to request access, then approve the identified assistant on the dashboard. Revocation blocks future tool calls.
- Backend D1 database: a separate synthetic-only database with migrations in migrations/. Resources and audit entries are immutable.

Clerk verifies account identity; Rust checks the token signature, issuer, expiry, token type, audience, and account or OAuth client identity as applicable. Each private operation is scoped to the authenticated account and explicit per-client grant. The OAuth client compatibility and end-to-end signed-in grant flow still require verification.

Run cargo test and python3 tests/schema_test.py. Build the frontend with cd web && npm ci && npm run build, then build the Worker using Rustup stable and worker-build --release. Compiled assets are embedded in the Rust Worker.

Configure VITE_CLERK_PUBLISHABLE_KEY in the ignored web/.env.local. Never publish secret keys or health records. Do not bind Wilhelmina resources to AWG. The development issuer uses publicly available JWKS; no Clerk secret is embedded in the Worker.
