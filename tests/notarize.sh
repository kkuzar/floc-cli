#!/bin/bash
# Exercise the release gate without any real credentials or network calls.
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export RUNNER_TEMP="$tmp" PATH="$tmp:$PATH"
mkdir "$tmp/commands"
cat > "$tmp/mock" <<'MOCK'
#!/bin/bash
set -eu
case "${0##*/}" in
  base64) cat ;;
  security)
    if [[ $1 == list-keychains && $4 == -s ]]; then
      echo "$5" > "$RUNNER_TEMP/commands/chain"
    elif [[ $1 == find-identity ]]; then
      printf '1) %040d "Developer ID Application: Example"\n' 1
    fi ;;
  codesign)
    [[ "$*" == *fi.kuzar.cli.floc* ]]
    [[ "${!#}" == bin/floc ]]
    if [[ $1 == --keychain ]]; then
      test "$2" = "$(cat "$RUNNER_TEMP/commands/chain")"
      [[ "$*" == *"--options runtime --timestamp"* ]]
    fi
    echo "$1" >> "$RUNNER_TEMP/commands/sign" ;;
  xcrun) test "$1 $2" = "notarytool submit" ;;
  plutil) echo "$STATUS" ;;
esac
MOCK
chmod +x "$tmp/mock"
for tool in security codesign ditto xcrun plutil base64; do
  ln -s mock "$tmp/$tool"
done
export MACOS_NOTARY_KEY_ID=test MACOS_NOTARY_ISSUER_ID=test MACOS_NOTARY_KEY=test
export MACOS_SIGN_PASSWORD=test STATUS=Accepted
unset MACOS_SIGN_P12
if scripts/notarize-macos.sh 2>/dev/null; then exit 1; fi
export MACOS_SIGN_P12=test
if STATUS=Invalid scripts/notarize-macos.sh; then exit 1; fi
scripts/notarize-macos.sh
test "$(cat "$tmp/commands/sign")" = "$(printf '%s\n' --keychain --verify --keychain --verify)"
test -z "$(find "$tmp" -name 'floc.*' -print)"
