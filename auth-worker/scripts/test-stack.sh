#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
root="$(pwd)"
temp="$(mktemp -d /tmp/awg-test-stack.XXXXXX)"
trap 'rm -rf "$temp"' EXIT
mkdir -p "$temp/auth" "$temp/awg"
(cd web && npm run build)
(cd auth-worker && npm run typecheck && npm test && npx wrangler deploy --dry-run --outdir "$temp/auth")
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
(cd auth-worker && AWG_AUTH_BUILD_DIR="$temp/auth" node test/worker-d1.mjs && AWG_STACK_DIR="$temp" node test/stack.mjs)
