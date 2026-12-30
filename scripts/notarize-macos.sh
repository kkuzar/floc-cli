#!/bin/bash
set -euo pipefail
umask 077
: "${MACOS_SIGN_P12:?}" "${MACOS_SIGN_PASSWORD:?}" "${MACOS_NOTARY_KEY:?}"
: "${MACOS_NOTARY_KEY_ID:?}" "${MACOS_NOTARY_ISSUER_ID:?}" "${RUNNER_TEMP:?}"

binary=bin/floc-rust
bundle_id=fi.kuzar.cli.floc
tmp=$(mktemp -d "$RUNNER_TEMP/floc.XXXXXXXX")
chain="$tmp/signing.keychain-db"
cleanup() {
  security delete-keychain "$chain" >/dev/null 2>&1 || true
  rm -rf "$tmp"
}
trap cleanup EXIT

printf %s "$MACOS_SIGN_P12" | base64 -D > "$tmp/sign.p12"
printf %s "$MACOS_NOTARY_KEY" | base64 -D > "$tmp/key.p8"
unset MACOS_SIGN_P12 MACOS_NOTARY_KEY
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$chain"
security list-keychains -d user -s "$chain" "$HOME/Library/Keychains/login.keychain-db"
security unlock-keychain -p "$password" "$chain"
security import "$tmp/sign.p12" -k "$chain" -P "$MACOS_SIGN_PASSWORD" -T /usr/bin/codesign
unset MACOS_SIGN_PASSWORD
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$chain" >/dev/null
unset password
identity=$(security find-identity -v -p codesigning "$chain" | awk '/Developer ID Application:/ {print $2}')
[[ "$identity" =~ ^[0-9A-Fa-f]{40}$ ]] || { echo "Expected exactly one Developer ID Application identity" >&2; exit 1; }
echo "Signing $binary"
codesign --keychain "$chain" --force --sign "$identity" --identifier "$bundle_id" \
  --options runtime --timestamp "$binary"
echo "Checking signature"
codesign --verify --strict -R="identifier \"$bundle_id\" and anchor apple generic and certificate leaf[subject.OU] = \"B6NTZ99L69\"" "$binary"

ditto -c -k --keepParent "$binary" "$tmp/floc.zip"
echo "Submitting to Apple"
xcrun notarytool submit "$tmp/floc.zip" --key "$tmp/key.p8" \
  --key-id "$MACOS_NOTARY_KEY_ID" --issuer "$MACOS_NOTARY_ISSUER_ID" \
  --wait --timeout 30m --output-format json > "$tmp/receipt.json"
status=$(plutil -extract status raw -o - "$tmp/receipt.json")
echo "Notarization $(plutil -extract id raw -o - "$tmp/receipt.json"): $status"
[[ "$status" == Accepted ]]
