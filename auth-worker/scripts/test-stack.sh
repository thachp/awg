#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
root="$(pwd)"
temp="$(mktemp -d /tmp/awg-test-stack.XXXXXX)"
trap 'rm -rf "$temp"' EXIT
mkdir -p "$temp/auth" "$temp/awg"
(cd web && npm run build)
(cd auth-worker && npm run typecheck && npm test && npx wrangler deploy --dry-run --outdir "$temp/auth")
# Isolated test build only: replace the actual provider's public key in the
# temporary bundled output with a generated test RSA key. No fixture signer is
# embedded in or accepted by production; all token exchange checks remain active.
(cd auth-worker && node --experimental-strip-types --input-type=module - "$temp" <<'JS'
import {readFile,writeFile} from "node:fs/promises";
import {generateKeyPair,exportJWK} from "jose";
import {CHATGPT_JWKS} from "./src/chatgpt-client-keys.ts";
const temp=process.argv[2], path=temp+"/auth/worker.js";
const {privateKey,publicKey}=await generateKeyPair("RS256",{extractable:true});
const priv=await exportJWK(privateKey), pub=await exportJWK(publicKey);
const original=CHATGPT_JWKS.keys[0],kid="local-fixture-rsa";
let bundled=await readFile(path,"utf8");
for(const [from,to] of [[original.n,pub.n],[original.kid,kid]]){if(!bundled.includes(from))throw Error("test key substitution missing");bundled=bundled.replaceAll(from,to)}
await writeFile(path,bundled);
await writeFile(temp+"/client-test-fixture.json",JSON.stringify({privateJwk:priv,kid}),{mode:0o600});
JS
)
worker-build --release
cp build/index.js build/index_bg.wasm "$temp/awg/"
python3 - "$temp" <<'PY'
import sqlite3,json,pathlib,sys
temp=pathlib.Path(sys.argv[1])
for folder,out in [('migrations','primary'),('ledger_migrations','ledger'),('auth-worker/migrations','auth')]:
 arr=[]
 for path in sorted(pathlib.Path(folder).glob('*.sql')):
  accum=''
  for char in path.read_text():
   accum+=char
   if char==';' and sqlite3.complete_statement(accum):
    if accum.strip(): arr.append(accum)
    accum=''
  assert not accum.strip() or accum.strip().startswith('--')
 (temp/(out+'.json')).write_text(json.dumps(arr))
PY
(cd auth-worker && AWG_AUTH_BUILD_DIR="$temp/auth" node test/worker-d1.mjs && AWG_STACK_DIR="$temp" node test/stack.mjs && AWG_STACK_DIR="$temp" AWG_STACK_REAL_MODE=1 node test/stack.mjs && AWG_STACK_DIR="$temp" AWG_STACK_CLAUDE_MODE=1 node test/stack.mjs && AWG_STACK_DIR="$temp" AWG_STACK_GROK_MODE=1 node test/stack.mjs && AWG_STACK_DIR="$temp" AWG_STACK_CLAUDE_MODE=1 AWG_STACK_CAREGIVER_MODE=1 node test/stack.mjs)
