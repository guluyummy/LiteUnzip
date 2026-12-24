#!/bin/bash
set -euo pipefail

mode=${1:?请指定 developer-id 或 notarize}
app='target/release/轻解压.app'
helper="$app/Contents/Helpers/zip-list"
case "$mode" in
  developer-id|notarize) ;;
  *) echo '签名方式无效' >&2; exit 1 ;;
esac

: "${MAC_CERT_P12_BASE64:?缺少 Developer ID 证书}" "${MAC_CERT_PASSWORD:?缺少证书密码}"
if [[ "$mode" == notarize ]]; then
  : "${ASC_KEY_BASE64:?缺少公证密钥}" "${ASC_KEY_ID:?缺少密钥 ID}" "${ASC_ISSUER_ID:?缺少签发者 ID}"
fi

umask 077
work=$(mktemp -d "${RUNNER_TEMP:?}/sign.XXXXXXXX")
keychain="$work/sign.keychain-db"
cleanup() {
  security delete-keychain "$keychain" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$keychain"
security unlock-keychain -p "$password" "$keychain"
printf '%s' "$MAC_CERT_P12_BASE64" | base64 -D > "$work/cert.p12"
security import "$work/cert.p12" -k "$keychain" -P "$MAC_CERT_PASSWORD" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null
identity=$(security find-identity -v -p codesigning "$keychain" | awk '/"Developer ID Application:/ {print $2}')
[[ "$identity" =~ ^[0-9A-Fa-f]{40}$ ]] || { echo '需要唯一有效的 Developer ID Application 身份' >&2; exit 1; }
for item in "$helper" "$app"; do
  codesign --force --keychain "$keychain" --sign "$identity" --options runtime --timestamp "$item"
done
codesign --verify --deep --strict "$app"
if [[ "$mode" == notarize ]]; then
  printf '%s' "$ASC_KEY_BASE64" | base64 -D > "$work/key.p8"
  ditto -c -k --sequesterRsrc --keepParent "$app" "$work/submit.zip"
  xcrun notarytool submit "$work/submit.zip" --key "$work/key.p8" --key-id "$ASC_KEY_ID" \
    --issuer "$ASC_ISSUER_ID" --wait --output-format json | jq -e '.status == "Accepted"'
  xcrun stapler staple "$app"
  xcrun stapler validate "$app"
fi
