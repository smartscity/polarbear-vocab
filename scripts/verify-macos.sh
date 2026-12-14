#!/usr/bin/env bash
set -euo pipefail

tag=${1:?Release tag}
out=${2:?Directory with DMG, app ZIP and SHA256-macOS.txt}
base="Polarbear-Vocab-${tag#v}-macOS-universal"
dmg="$out/$base.dmg"
tmp=$(mktemp -d)
mounted=false
cleanup() {
  if [[ "$mounted" == true ]]; then
    hdiutil detach "$tmp/volume" || return 1
  fi
  rm -rf -- "$tmp"
}
trap cleanup EXIT

verify_signature() {
  local info
  codesign --verify --strict --deep "$1"
  info=$(codesign -dv --verbose=4 "$1" 2>&1)
  grep -Fxq "TeamIdentifier=${APPLE_TEAM_ID:?}" <<< "$info"
  grep -q '^Authority=Developer ID Application: ' <<< "$info"
  xcrun stapler validate "$1"
}

(cd "$out" && shasum -a 256 -c SHA256-macOS.txt)
verify_signature "$dmg"
spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
ditto -x -k "$out/$base.app.zip" "$tmp/zip"
hdiutil attach "$dmg" -mountpoint "$tmp/volume" -readonly -nobrowse
mounted=true
for location in zip volume; do
  app="$tmp/$location/Polarbear Vocab.app"
  verify_signature "$app"
  spctl --assess --type execute --verbose=2 "$app"
  plist="$app/Contents/Info.plist"
  [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")" == "${tag#v}" ]]
  [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$plist")" == com.polarbear.vocab ]]
  lipo "$app/Contents/MacOS/polarbear-vocab-app" -verify_arch arm64 x86_64
  cmp data/preloaded/LICENSE.txt "$app/Contents/Resources/lexicon-LICENSE.txt"
  db="$app/Contents/Resources/content.db"
  [[ "$(sqlite3 -readonly "$db" 'PRAGMA integrity_check; PRAGMA foreign_key_check; SELECT COUNT(*) FROM dataset WHERE preloaded = 1;')" == $'ok\n6' ]]
done
cmp "$tmp/"{zip,volume}"/Polarbear Vocab.app/Contents/MacOS/polarbear-vocab-app"
