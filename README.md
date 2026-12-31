# AWG — Your wellness journal

[A Wellness Guide](https://awg.dev) is a personal wellness journal for U.S. adults recording their own health observations. Track symptoms, pain, measurements, medication use and daily events, and review or export your history. Use the web journal directly or connect an authorized AI assistant. AWG is not a healthcare provider, diagnostic tool or emergency service.

## Connect your assistant

**MCP server: `https://awg.dev/mcp`**

Authentication: **OAuth** (authorization code with S256 PKCE).

1. In your assistant's custom connector or app settings, add a remote MCP server named AWG using the address above.
2. Sign in to AWG (or create an account using Google or verified email and password).
3. Complete journal setup in the OAuth onboarding screen: accept collection consent, choose display units and timezone, and separately approve the assistant's read and/or write permission.
4. Return to the assistant and refresh/enable AWG's tools. A new user's journal is created during onboarding; visiting the dashboard first is not required.
5. Confirm private tool access before sending personal information. If connection fails, reconnect and complete onboarding; do not submit health information until access is confirmed.

Access tokens last one hour. Assistants that request and support OAuth refresh tokens can renew without signing in again. AWG checks current journal permissions on every call, including after renewal.

Private journal integrations are available for supported ChatGPT and Claude accounts. Other clients require a reviewed OAuth integration. See the [assistant setup guide](https://awg.dev/llms.txt) and [connection instructions](https://awg.dev/#connect). Users can manage their journal and revoke permissions at [My Journal](https://awg.dev/dashboard).

### Private MCP tools

- `get_my_personal_records`: retrieve the consenting account owner's requested journal records (read approval required).
- `log_my_personal_record`: record a user-reported observation, with an exact reported timestamp and idempotency key (write approval required).

Discover the schemas via MCP tools/list. Do not use obsolete test-workspace tools or invent missing observations, units, dates, or clinical facts.

## Development

The app uses a Rust WebAssembly Worker, React/TypeScript frontend, and a separate private Better Auth Worker for verified email/password, Google sign-in, passkeys and OAuth. Cloudflare D1 hosts isolated authentication, journal and privacy-authority databases. Journal contents are encrypted in the application before storage; permission checks and consent/deletion gates apply to each operation. Routine database access does not reveal plaintext journal contents. This is not a HIPAA-compliance claim.

- `src/` — Rust journal and MCP API.
- `web/` — frontend and public pages, including `llms.txt`.
- `auth-worker/` — Better Auth service and OAuth client registration.
- `migrations/`, `ledger_migrations/`, `auth-worker/migrations/` — separate database migrations.

Build and test with:

```sh
cd web && npm ci && npm run build && cd ..
cd auth-worker && npm ci && npm run typecheck && npm test && cd ..
cargo test
worker-build --release
bash auth-worker/scripts/test-stack.sh
```

Use fabricated records in all development and integration tests. Never commit credentials, encryption keys, or personal records. Production collection and MCP sharing have separate configuration gates; do not enable them in an unreviewed environment. Never reuse another project's storage or keys.

## Privacy and operations

- [Privacy policy](https://awg.dev/privacy)
- [Consumer health data privacy policy](https://awg.dev/consumer-health-privacy)
- [Personal journal privacy choices](https://awg.dev/personal-privacy)
- [Terms of service](https://awg.dev/terms)
- [Privacy and deletion operations](docs/PRIVACY-OPERATIONS.md)
- [Selective recovery procedure](docs/RECOVERY.md)
- [Application encryption](docs/PERSONAL-ENCRYPTION.md)

Do not roll back a serving database or restore historical grants. Revocation prevents future access; external copies and backup expiry are separate from active storage deletion. Provider terms and privacy settings must be reviewed before sharing personal information.

### Authorized users

Owners can invite a verified adult with separate read and append permissions using the account menu. New records only by default; past history and caregiver assistant access require explicit opt-in. See [caregiver sharing design](docs/CAREGIVER-SHARING.md).
