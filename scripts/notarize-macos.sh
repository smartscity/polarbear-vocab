#!/usr/bin/env bash
set -euo pipefail

upload=${1:?Path to a signed DMG or an archive of a signed app}
ticket_target=${2:?Path to the app or DMG to staple}
auth=(--key "${APPLE_API_KEY_PATH:?}" --key-id "${APPLE_API_KEY:?}" --issuer "${APPLE_API_ISSUER:?}")
receipt=${3:?"Receipt path outside the public release directory"}
digest=$(shasum -a 256 < "$upload")
digest=${digest%% *}
codesign --verify --strict --deep "$ticket_target"

# Keep the Apple submission ID and the digest together across polling retries.
if [[ ! -e "$receipt" ]]; then
  submission=$(xcrun notarytool submit "$upload" "${auth[@]}" --no-wait --output-format json \
    | python3 -c 'import json,sys,uuid; print(uuid.UUID(json.load(sys.stdin)["id"]))')
  printf '%s %s\n' "$submission" "$digest" > "$receipt"
fi
read -r submission submitted_digest < "$receipt"
[[ "$digest" == "$submitted_digest" ]] || { echo "Upload changed after submission." >&2; exit 1; }
echo "Checking Apple submission $submission"
xcrun notarytool wait "$submission" "${auth[@]}" --timeout 20m --output-format json
xcrun notarytool log "$submission" "${auth[@]}" | python3 -c '
import json, sys
report = json.load(sys.stdin)
if report.get("status") != "Accepted" or report.get("sha256") != sys.argv[1]:
    sys.exit("No matching accepted notarization report.")
print("Apple accepted SHA-256", sys.argv[1])
' "$digest"
xcrun stapler staple "$ticket_target"
xcrun stapler validate "$ticket_target"
codesign --verify --strict --deep "$ticket_target"
