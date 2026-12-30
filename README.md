# AWG — A Wellness Guide

Patient-owned chronic condition tracking with FHIR R4-compatible records, a web dashboard and a MCP synthetic preview and planned authenticated patient access.

See [the product specification](docs/PRODUCT.md).

## Status
This is an initial **read-only synthetic-data preview** in Rust, compiled to WebAssembly for Cloudflare Workers. It accepts no health data. Authentication, patient-scoped persistence, audit logging, imports, sharing, and authenticated MCP access must be implemented and independently verified before use with real patient records. The demo illustrates condition-specific views and FHIR resources, not clinical recommendations or a HIPAA-compliance claim.

Run `cargo test` for core tests. Build the React/TypeScript frontend with `cd web && npm ci && npm run build`, return to the repo root, then use the Rustup stable toolchain with `worker-build --release`. The compiled Vite assets are embedded into the dedicated Rust Worker. No second server or Next.js dependency.

MCP: POST /mcp (JSON-RPC; read-only fictional tools; 2025 protocol handshake). No real patient data or writes.

### Clerk development sign-in

The selected Clerk development application provides the public login interface. Set `VITE_CLERK_PUBLISHABLE_KEY` in the ignored `web/.env.local` before building; the development issuer is configured in the Rust Worker. The secret key is not used by the browser or the current deployed session verification route. The latter verifies signed RS256 tokens against the issuer's current public JWKS, checks expected issuer, validity, origin and session identifiers, and returns no personal claims. All clinical access remains disabled. OAuth MCP authorization, patient grants and audit records are still required before clinical use.

Build and deploy only the synthetic Worker; never copy Clerk secrets or actual health records into the repository. An actual signed-in test at the site is required to verify the development instance configuration.
