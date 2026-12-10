#!/usr/bin/env bash
set -euo pipefail

[[ "$(uname -sm)" == 'Darwin arm64' ]]
: "${RUNNER_TEMP:?Run on a disposable GitHub-hosted macOS runner}"
[[ "${GITHUB_ACTIONS:-}" == true ]]

signing_dir="$(mktemp -d "$RUNNER_TEMP/hotkey-signing.XXXXXXXX")"
output="$RUNNER_TEMP/signing-spike-output"
keychain="$signing_dir/signing.keychain-db"
identity="Hotkey CI Signing Spike"
password="$(openssl rand -hex 32)"
echo "::add-mask::$password"
trap 'security delete-keychain "$keychain" >/dev/null 2>&1 || true; rm -rf "$signing_dir"' EXIT
mkdir "$output"

openssl req -new -x509 -newkey rsa:3072 -nodes -days 14 \
  -subj "/CN=$identity" \
  -addext 'keyUsage=critical,digitalSignature' \
  -addext 'extendedKeyUsage=codeSigning' \
  -keyout "$signing_dir/codesign.key" -out "$output/codesign.pem"
openssl pkcs12 -export -inkey "$signing_dir/codesign.key" \
  -in "$output/codesign.pem" -out "$signing_dir/codesign.p12" -passout "pass:$password"
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 3600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$signing_dir/codesign.p12" -k "$keychain" -P "$password" -T /usr/bin/codesign
security list-keychains -d user -s "$keychain"
sudo security add-trusted-cert -d -r trustRoot -p codeSign \
  -k /Library/Keychains/System.keychain "$output/codesign.pem"
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain"
security find-identity -v -p codesigning "$keychain" | grep -F "$identity"

export CARGO_TARGET_DIR="$RUNNER_TEMP/hotkey-target"
export APPLE_SIGNING_IDENTITY="$identity"
export TAURI_SIGNING_PRIVATE_KEY="$signing_dir/updater.key"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$password"

source_file=apps/desktop/src-tauri/src/updater.rs
python3 - "$source_file" <<'PY'
from pathlib import Path
import sys

source = Path(sys.argv[1])
production = "https://update.hotkey.email/v1/"
contents = source.read_text()
if contents.count(production) != 1:
    raise SystemExit("Expected one compiled updater origin")
source.write_text(contents.replace(production, "https://localhost:8443/v1/"))
PY

cd apps/desktop
bun run tauri signer generate --password "$password" --write-keys "$TAURI_SIGNING_PRIVATE_KEY" >/dev/null
export HOTKEY_OFFICIAL_BUILD=1
HOTKEY_OFFICIAL_UPDATE_PUBLIC_KEY="$(cat "$TAURI_SIGNING_PRIVATE_KEY.pub")"
export HOTKEY_OFFICIAL_UPDATE_PUBLIC_KEY

base_version="$(bun -p 'require("./package.json").version')"
[[ "$base_version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
IFS=. read -r major minor patch <<< "$base_version"
next_version="$major.$minor.$((patch + 1))"
bundle="$CARGO_TARGET_DIR/release/bundle/macos"

for version in "$base_version" "$next_version"; do
  config='{"version":"'"$version"'","bundle":{"createUpdaterArtifacts":true,"macOS":{"minimumSystemVersion":"14.0"}},"plugins":{"updater":{"pubkey":"'"$HOTKEY_OFFICIAL_UPDATE_PUBLIC_KEY"'"}}}'
  bun run tauri build --bundles app --config "$config" -- --locked

  app="$bundle/Hotkey.app"
  codesign --verify --deep --strict "$app"
  codesign --verify -R "=anchor = H\"$(openssl x509 -in "$output/codesign.pem" -outform DER | shasum -a 1 | cut -d ' ' -f 1)\"" "$app"
  [[ "$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$app/Contents/Info.plist")" == "$version" ]]
  signature="$bundle/Hotkey.app.tar.gz.sig"
  base64 -D -i "$signature" | awk -F '\t' -v version="version:$version" '
    /^trusted comment:/ { for (i = 1; i <= NF; i++) if ($i == version) found = 1 }
    END { exit !found }
  '
  mkdir "$output/$version"
  mv "$bundle/Hotkey.app.tar.gz" "$signature" "$output/$version/"
  codesign -d -r- "$app" > "$signing_dir/$version.requirement" 2>&1
  sed -n '/^designated => /p' "$signing_dir/$version.requirement" > "$output/$version/designated-requirement.txt"
  test -s "$output/$version/designated-requirement.txt"
done

diff -u "$output/$base_version/designated-requirement.txt" "$output/$next_version/designated-requirement.txt"
printf '%s\n' "$base_version" "$next_version" > "$output/versions.txt"
