#!/usr/bin/env bash
set -euo pipefail

tag=${1:?Release tag}
dir=${2:?Path to the extracted macOS-signing-candidate artifact}
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ "$(git rev-parse "$tag^{commit}")" == "$(cat "$dir/commit.txt")" ]]
[[ "$(git rev-parse HEAD)" == "$(cat "$dir/commit.txt")" ]]
run=$(cat "$dir/run.txt")
[[ "$run" =~ ^[0-9]+$ ]]
gate=$(gh run view "$run" --repo smartscity/polarbear-vocab \
  --json workflowName,headSha,conclusion,event --jq '[.workflowName,.headSha,.conclusion,.event] | join("/")')
[[ "$gate" == "Release Gates/$(git rev-parse HEAD)/success/push" ]] || {
  echo "A successful Release Gates run for the tagged commit is required." >&2
  exit 1
}
(cd "$dir" && shasum -a 256 -c SHA256.txt)
[[ "${APPLE_TEAM_ID:?}" =~ ^[A-Z0-9]{10}$ ]]
[[ "${APPLE_SIGNING_IDENTITY:?}" == "Developer ID Application: "*"($APPLE_TEAM_ID)" ]]
base="Polarbear-Vocab-${tag#v}-macOS-universal"
app="$dir/staging/Polarbear Vocab.app"
out="$dir/dist"
dmg="$out/$base.dmg"
notarize="$(dirname "$0")/notarize-macos.sh"

sign() {
  local target=$1
  codesign --keychain "${SIGNING_KEYCHAIN:?}" --force --timestamp --sign "$APPLE_SIGNING_IDENTITY" "${@:2}" "$target"
  codesign --verify --deep --strict "$target"
  local info
  info=$(codesign -dv --verbose=4 "$target" 2>&1)
  grep -Fxq "TeamIdentifier=$APPLE_TEAM_ID" <<< "$info"
  grep -Fxq "Authority=$APPLE_SIGNING_IDENTITY" <<< "$info"
}

if [[ ! -e "$dir/app.zip" ]]; then
  mkdir -p "$out" "$dir/staging"
  ditto -x -k "$dir/candidate.app.zip" "$dir/staging"
  plist="$app/Contents/Info.plist"
  [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$plist")" == com.polarbear.vocab ]]
  [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")" == "${tag#v}" ]]
  lipo "$app/Contents/MacOS/polarbear-vocab-app" -verify_arch arm64 x86_64
  cmp data/preloaded/LICENSE.txt "$app/Contents/Resources/lexicon-LICENSE.txt"
  sign "$app" --options runtime
  ditto -c -k --sequesterRsrc --keepParent "$app" "$dir/app.zip"
fi
if ! xcrun stapler validate "$app" >/dev/null 2>&1; then
  bash "$notarize" "$dir/app.zip" "$app" "$dir/app.receipt"
fi
if [[ ! -f "$dmg" ]]; then
  ditto -c -k --sequesterRsrc --keepParent "$app" "$out/$base.app.zip"
  [[ -L "$dir/staging/Applications" ]] || ln -s /Applications "$dir/staging/Applications"
  hdiutil create -volname "Polarbear Vocab" -srcfolder "$dir/staging" -fs HFS+ -format UDZO "$dmg"
  sign "$dmg"
fi
if ! xcrun stapler validate "$dmg" >/dev/null 2>&1; then
  bash "$notarize" "$dmg" "$dmg" "$dir/dmg.receipt"
fi
(cd "$out" && shasum -a 256 "$base.dmg" "$base.app.zip" > SHA256-macOS.txt)
bash "$(dirname "$0")/verify-macos.sh" "$tag" "$out"
