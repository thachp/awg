#!/usr/bin/env bash
# Owner-run production recovery-kit ceremony. Creates a NEW candidate key only.
# Never accesses or changes the live Worker. No plaintext key written to disk.
set -euo pipefail
set +x
umask 077
[[ -t 0 && -t 1 ]] || { echo 'Run directly in your private terminal, not an agent or redirected session.' >&2; exit 1; }
AGE="$(command -v age || true)"
if [[ -z "$AGE" && -x "$HOME/.local/bin/age" ]]; then AGE="$HOME/.local/bin/age"; fi
[[ -n "$AGE" ]] || { echo 'Install the official age encryption utility first (https://age-encryption.org/).' >&2; exit 1; }
command -v node >/dev/null || { echo 'Node.js is required.' >&2; exit 1; }

verify() {
  local dir="$1"
  [[ -d "$dir" && -f "$dir/awg-production-ring.age" && -f "$dir/recovery-metadata.json" ]] || { echo 'Recovery kit is incomplete.' >&2; return 1; }
  # age opens/decrypts the kit only into an in-memory validation pipe.
  # node emits only non-secret metadata. Never use 'age -d' without a pipe.
  "$AGE" -d "$dir/awg-production-ring.age" | node -e '
    const fs=require("node:fs"), crypto=require("node:crypto");
    let data=fs.readFileSync(0);
    try {
      const meta=JSON.parse(fs.readFileSync(process.argv[1],"utf8"));
      const ring=JSON.parse(data.toString("utf8"));
      if(Object.keys(ring).sort().join(",")!=="active,keys" || !/^prod-[A-Za-z0-9_-]{1,27}$/.test(ring.active) ||
         !ring.keys || Object.keys(ring.keys).length!==1 || !/^[A-Za-z0-9_-]{43}$/.test(ring.keys[ring.active]||"") ||
         Buffer.from(ring.keys[ring.active],"base64url").length!==32 ||
         meta.version!==ring.active || crypto.createHash("sha256").update(data).digest("hex")!==meta.fingerprint) throw Error();
      console.log("RECOVERY VERIFIED — "+meta.version+" / SHA-256: "+meta.fingerprint);
    } catch { console.error("Recovery verification FAILED; do not deploy this key.");process.exitCode=1; }
    finally {data.fill(0)}
  ' "$dir/recovery-metadata.json"
}
if [[ "${1:-}" == "--verify" ]]; then
  [[ "$#" == 2 ]] || { echo "Usage: $0 --verify /path/to/offline-kit"; exit 1; }
  verify "$2"
  exit
fi

base="${1:-$HOME/.awg-recovery}"
[[ "$#" -le 1 ]] || { echo "Usage: $0 [/local/private/folder]"; exit 1; }
case "$base" in "$HOME/awg"|"$HOME/awg/"*) echo 'Do not save a recovery kit inside the repository.' >&2; exit 1;; esac
printf '\nAWG OFFLINE RECOVERY KIT (candidate key, no live changes)\n'
printf '\n1. Choose a private high-entropy passphrase (e.g. at least six random words).\n'
printf '2. Enter it only into the age prompt on this Mac. Do not paste it into chat.\n'
printf '3. Keep the passphrase in a separate owner-controlled location.\n'
printf '4. After creation, verify the encrypted file by re-entering your passphrase.\n'
printf '5. Copy the encrypted kit to an offline drive and verify that copy.\n\n'
printf 'Press Enter to create a NEW candidate key, or Ctrl-C to stop: '
read -r _
if [[ -L "$base" ]]; then echo 'Choose a real local directory, not a symlink.' >&2; exit 1; fi
if [[ ! -d "$base" ]]; then mkdir -m 700 -p "$base"; fi
base="$(cd "$base" && pwd -P)"
repo="$(cd "$(dirname "$0")/.." && pwd -P)"
case "$base" in "$repo"|"$repo/"*) echo 'Do not save a recovery kit inside the repository.' >&2; exit 1;; esac
mode="$(stat -f %Lp "$base")"
if [[ "$mode" != 700 ]]; then echo 'Choose a dedicated private directory with mode 700; no permissions were changed.' >&2; exit 1; fi
# Never overwrite an earlier kit; the unique directory is mode 0700.
kit="$(mktemp -d "$base/awg-production-$(date -u +%Y%m%d)-XXXXXX")"
chmod 700 "$kit"
printf '\nEnter your private passphrase in the next prompt. Do not leave it blank.\n'
# The only plaintext ring goes via a process pipe directly to age.
node -e '
  const fs=require("node:fs"),crypto=require("node:crypto");
  const version="prod-"+new Date().toISOString().slice(0,10).replaceAll("-","")+"-"+crypto.randomBytes(4).toString("hex");
  const key=crypto.randomBytes(32);
  const ring=Buffer.from(JSON.stringify({active:version,keys:{[version]:key.toString("base64url")}}));
  const metadata={version,fingerprint:crypto.createHash("sha256").update(ring).digest("hex"),createdAt:new Date().toISOString(),status:"candidate-not-deployed"};
  fs.writeFileSync(process.argv[1],JSON.stringify(metadata,null,2)+"\n",{mode:0o600,flag:"wx"});
  process.stdout.write(ring,()=>{key.fill(0);ring.fill(0)});
' "$kit/recovery-metadata.json" | "$AGE" --passphrase --output "$kit/awg-production-ring.age"
chmod 600 "$kit/awg-production-ring.age" "$kit/recovery-metadata.json"
printf '\nVerify recovery by entering the SAME passphrase once more.\n'
verify "$kit"
printf '\nEncrypted kit created at: %s\n' "$kit"
printf 'Copy this entire folder to your offline USB/storage, then verify the copied folder:\n'
printf '  bash %q --verify "/Volumes/YOUR-OFFLINE-DRIVE/%s"\n' "$0" "$(basename "$kit")"
printf '\nProduction has NOT changed. Only share the RECOVERY VERIFIED line (not the passphrase, files, or key).\n'
