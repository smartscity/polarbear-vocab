# macOS release

The tag supplies the version. The GitHub workflow has read-only repository access. A release host with the existing Developer ID Application identity handles Apple signing and notarization. Never publish the intermediate Actions archive.

1. Run `pnpm run check`, `pnpm run build`, `pnpm --filter @polarbear/vocab-ui run storybook:build` and `pnpm run test:visual`. Push the reviewed commit and a new annotated version tag.
2. Confirm all three Release Gates jobs succeeded for the exact tag and commit. On a clean checkout at that commit, download the `macOS-signing-candidate` artifact to a new directory with `gh run download "$RUN" -n macOS-signing-candidate -D "$DIR"`. Check the Actions artifact digest during download.
3. Provide `APPLE_TEAM_ID`, `APPLE_SIGNING_IDENTITY` and `SIGNING_KEYCHAIN` for the existing signing identity. Set `APPLE_API_KEY_PATH`, `APPLE_API_KEY` and `APPLE_API_ISSUER` for notarytool. Keep credentials outside the checkout and shell history.
4. Run `bash scripts/sign-macos.sh "$TAG" "$DIR"`. The script signs the universal app with hardened runtime, verifies the Apple report against the submitted archive digest and staples the app. It then creates, signs and notarizes the DMG. The ZIP includes the stapled app. If waiting fails, rerun with the same directory to resume from the receipt. If upload fails without a receipt, inspect notarytool history before resubmitting. Never replace an artifact while a submission is pending.
5. Publish the verified DMG, app ZIP and SHA256-macOS.txt from `$DIR/dist` together using `gh release create "$TAG" "$DIR"/dist/* --verify-tag --title "Polarbear Vocab $TAG" --notes-file "$NOTES"`. Download all three publicly into a separate directory and rerun `bash scripts/verify-macos.sh "$TAG" "$DOWNLOAD"`. Compare the downloaded hashes against the signed release files.

Verification covers the team, bundle identifier, version, both CPU slices, notarization tickets, Gatekeeper, database integrity, license notice and matching app executables. It does not install the app or exercise real user databases.
