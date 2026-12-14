#!/usr/bin/env bash
set -euo pipefail

tag=${1:?Release tag}
dir=${2:?Path to the extracted macOS-signing-candidate artifact}
node "$(dirname "$0")/verify-release-run.mjs" "$tag" "$dir"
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
  for attempt in 1 2 3; do
    if codesign --keychain "${SIGNING_KEYCHAIN:?}" --force --timestamp=http://timestamp.apple.com/ts01 \
        --sign "$APPLE_SIGNING_IDENTITY" "${@:2}" "$target"; then break; fi
    [[ "$attempt" != 3 ]] || return 1
    sleep 4
  done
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
codesign --verify --strict "$dmg"
if [[ "${3:-}" == "--stage-dmg" ]]; then
  echo "Signed DMG staged for submission. Do not publish before notarization."
  exit 0
fi
if ! xcrun stapler validate "$dmg" >/dev/null 2>&1; then
  bash "$notarize" "$dmg" "$dmg" "$dir/dmg.receipt"
fi
(cd "$out" && shasum -a 256 "$base.dmg" "$base.app.zip" > SHA256-macOS.txt)
bash "$(dirname "$0")/verify-macos.sh" "$tag" "$out"
