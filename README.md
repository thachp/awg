# AWG — A Wellness Guide

Patient-owned chronic condition tracking with FHIR R4-compatible records, a web dashboard and a MCP synthetic preview and planned authenticated patient access.

See [the product specification](docs/PRODUCT.md).

## Status
This is an initial **read-only synthetic-data preview** in Rust, compiled to WebAssembly for Cloudflare Workers. It accepts no health data. Authentication, patient-scoped persistence, audit logging, imports, sharing, and authenticated MCP access must be implemented and independently verified before use with real patient records. The demo illustrates condition-specific views and FHIR resources, not clinical recommendations or a HIPAA-compliance claim.

Run `cargo test` for core tests. Build the React/TypeScript frontend with `cd web && npm ci && npm run build`, return to the repo root, then use the Rustup stable toolchain with `worker-build --release`. The compiled Vite assets are embedded into the dedicated Rust Worker. No second server or Next.js dependency.

MCP: POST /mcp (JSON-RPC; read-only fictional tools; 2025 protocol handshake). No real patient data or writes.
