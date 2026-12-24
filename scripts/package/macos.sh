#!/usr/bin/env bash
# Builds "Fauste Keys.app" as a universal binary (Apple silicon and Intel)
# and packs it in a .dmg with a .sha256, in dist/. Runs on macOS.
#
#   scripts/package/macos.sh [version]
#
# PREBUILT_DIR, when set, holds binaries already built for this release as
# <dir>/macos-binary-<target>/ (the app and the plugin helper: the CI build
# artefacts); they are used instead of compiling that architecture again.
#
# Signing and notarisation run when their secrets are set:
#   APPLE_CERT_P12 (base64 of a Developer ID Application .p12),
#   APPLE_CERT_PASSWORD, and for notarisation APPLE_ID, APPLE_TEAM_ID,
#   APPLE_APP_PASSWORD (an app-specific password).
# Without them the app is unsigned: Gatekeeper then asks to confirm the
# first start (see the user guide).
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
version="${1:-$(sed -n 's/^version = "\(.*\)"$/\1/p' "${root}/Cargo.toml" | head -n1)}"
dist="${root}/dist"
work="${dist}/staging/macos"
targets=(aarch64-apple-darwin x86_64-apple-darwin)
app="${work}/Fauste Keys.app"
dmg="${dist}/fauste-keys-${version}-macos-universal.dmg"

rm -rf "${work}"
mkdir -p "${work}" "${app}/Contents/MacOS" "${app}/Contents/Resources/licenses"

# 1. Each program (the app, and the plugin helper it runs from its own
# folder) as one binary for both architectures.
programs=(fauste-keys fauste-keys-plugin-host)
for target in "${targets[@]}"; do
  prebuilt="${PREBUILT_DIR:-}/macos-binary-${target}"
  built="${work}/bin/${target}"
  mkdir -p "${built}"
  if [ -n "${PREBUILT_DIR:-}" ] && [ -f "${prebuilt}/fauste-keys" ] \
    && [ -f "${prebuilt}/fauste-keys-plugin-host" ]; then
    for program in "${programs[@]}"; do cp "${prebuilt}/${program}" "${built}/"; done
    # Artefacts lose the executable bit.
    chmod +x "${built}"/*
    continue
  fi
  rustup target add "${target}" >/dev/null
  (cd "${root}" && cargo build --release --locked --target "${target}" -p fk-app -p fk-plugins \
    --bin fauste-keys --bin fauste-keys-plugin-host)
  for program in "${programs[@]}"; do cp "${root}/target/${target}/release/${program}" "${built}/"; done
done
for program in "${programs[@]}"; do
  lipo -create -output "${app}/Contents/MacOS/${program}" \
    "${work}/bin/aarch64-apple-darwin/${program}" "${work}/bin/x86_64-apple-darwin/${program}"
done
"${app}/Contents/MacOS/fauste-keys" --version

# 2. Bundle metadata, icon and notices.
sed "s/@VERSION@/${version}/g" "${root}/packaging/macos/Info.plist" > "${app}/Contents/Info.plist"
iconset="${work}/fauste-keys.iconset"
mkdir -p "${iconset}"
for n in 16 32 128 256 512; do
  cp "${root}/packaging/icons/fauste-keys-${n}.png" "${iconset}/icon_${n}x${n}.png"
  double=$((n * 2))
  cp "${root}/packaging/icons/fauste-keys-${double}.png" "${iconset}/icon_${n}x${n}@2x.png"
done
iconutil -c icns -o "${app}/Contents/Resources/fauste-keys.icns" "${iconset}"
cp "${root}/LICENSE" "${root}/NOTICE" "${app}/Contents/Resources/licenses/"
cp "${root}/crates/fk-app/assets/fonts/OFL.txt" "${app}/Contents/Resources/licenses/Inter-OFL.txt"
cp "${root}/crates/fk-app/assets/fonts/NotoMusic-OFL.txt" "${app}/Contents/Resources/licenses/NotoMusic-OFL.txt"
cp "${root}/crates/fk-app/assets/licenses/Phosphor-MIT.txt" "${app}/Contents/Resources/licenses/Phosphor-MIT.txt"
if command -v cargo-about >/dev/null; then
  (cd "${root}" && cargo about generate --locked -m crates/fk-app/Cargo.toml -c about.toml \
    -o "${app}/Contents/Resources/licenses/THIRD-PARTY.html" about.hbs)
fi

# 3. Signing (hardened runtime, for notarisation).
identity=""
if [ -n "${APPLE_CERT_P12:-}" ]; then
  keychain="${work}/signing.keychain-db"
  password="$(uuidgen)"
  security create-keychain -p "${password}" "${keychain}"
  security set-keychain-settings -lut 3600 "${keychain}"
  security unlock-keychain -p "${password}" "${keychain}"
  printf '%s' "${APPLE_CERT_P12}" | base64 --decode > "${work}/cert.p12"
  security import "${work}/cert.p12" -k "${keychain}" -P "${APPLE_CERT_PASSWORD:-}" \
    -T /usr/bin/codesign
  rm -f "${work}/cert.p12"
  security set-key-partition-list -S apple-tool:,apple: -s -k "${password}" "${keychain}" >/dev/null
  # shellcheck disable=SC2046 # one word per keychain path, as listed
  security list-keychains -d user -s "${keychain}" $(security list-keychains -d user | tr -d '"')
  identity="$(security find-identity -v -p codesigning "${keychain}" \
    | sed -n 's/.*"\(Developer ID Application:.*\)"/\1/p' | head -n1)"
  # The hardened runtime needs an entitlement for the microphone (the app)
  # and one to load plugins signed by others (the helper).
  codesign --force --options runtime --timestamp --sign "${identity}" \
    --entitlements "${root}/packaging/macos/plugin-host.entitlements" \
    "${app}/Contents/MacOS/fauste-keys-plugin-host"
  codesign --force --options runtime --timestamp --sign "${identity}" \
    --entitlements "${root}/packaging/macos/app.entitlements" "${app}"
  codesign --verify --strict --verbose=2 "${app}"
else
  # Unsigned release: an ad-hoc signature seals the bundle, so macOS offers
  # to open it (Privacy & Security → Open Anyway) instead of calling it damaged.
  codesign --force --deep --sign - "${app}"
fi

# 4. Disk image with an Applications link.
image="${work}/image"
mkdir -p "${image}"
cp -R "${app}" "${image}/"
ln -s /Applications "${image}/Applications"
rm -f "${dmg}"
# An explicit size: hdiutil's own estimate from -srcfolder sometimes falls
# short ("create failed - No space left on device" on the CI runners).
size_mb=$(( $(du -sm "${image}" | cut -f1) + 64 ))
hdiutil create -volname "Fauste Keys" -srcfolder "${image}" -size "${size_mb}m" -ov -format UDZO "${dmg}" >/dev/null

# 5. Notarisation.
if [ -n "${identity}" ]; then
  codesign --force --timestamp --sign "${identity}" "${dmg}"
  if [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ] && [ -n "${APPLE_APP_PASSWORD:-}" ]; then
    xcrun notarytool submit "${dmg}" --apple-id "${APPLE_ID}" --team-id "${APPLE_TEAM_ID}" \
      --password "${APPLE_APP_PASSWORD}" --wait
    xcrun stapler staple "${dmg}"
  fi
fi

(cd "${dist}" && shasum -a 256 "$(basename "${dmg}")" > "$(basename "${dmg}").sha256")
echo "${dmg}"
