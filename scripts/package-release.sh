#!/usr/bin/env bash
# Builds the release binaries for one target (the app and the plugin helper
# it runs from its own folder) and packs them with their notices.
#
#   scripts/package-release.sh <target> [version]
#
# Produces dist/fauste-keys-<version>-<target>.tar.gz (.zip on Windows)
# and a .sha256 file next to it. The version defaults to the workspace
# version in Cargo.toml.
set -euo pipefail

target="${1:?usage: package-release.sh <target> [version]}"
version="${2:-$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n1)}"
name="fauste-keys-${version}-${target}"
root="$(cd "$(dirname "$0")/.." && pwd)"
dist="${root}/dist"
stage="${dist}/${name}"

cd "${root}"
cargo build --release --locked --target "${target}" -p fk-app -p fk-plugins \
  --bin fauste-keys --bin fauste-keys-plugin-host

suffix=""
case "${target}" in *windows*) suffix=".exe" ;; esac
binaries=("fauste-keys${suffix}" "fauste-keys-plugin-host${suffix}")
case "${target}" in
  *linux*)
    for exe in "${binaries[@]}"; do
      "${root}/scripts/check-runtime-deps.sh" "${root}/target/${target}/release/${exe}"
    done ;;
esac

rm -rf "${stage}"
mkdir -p "${stage}/licenses"
for exe in "${binaries[@]}"; do cp "${root}/target/${target}/release/${exe}" "${stage}/"; done
cp "${root}/README.md" "${root}/CHANGELOG.md" "${stage}/"
cp "${root}/crates/fk-app/assets/fonts/OFL.txt" "${stage}/licenses/Inter-OFL.txt"
cp "${root}/crates/fk-app/assets/fonts/NotoMusic-OFL.txt" "${stage}/licenses/NotoMusic-OFL.txt"
cp "${root}/crates/fk-app/assets/licenses/Phosphor-MIT.txt" "${stage}/licenses/Phosphor-MIT.txt"
cp "${root}/LICENSE" "${root}/NOTICE" "${stage}/"
if command -v cargo-about >/dev/null; then
  # The notices cover exactly the crates this build links.
  cargo about generate --locked -m "${root}/crates/fk-app/Cargo.toml" -c "${root}/about.toml" \
    -o "${stage}/licenses/THIRD-PARTY.html" "${root}/about.hbs"
elif [ -n "${CI:-}" ]; then
  echo "cargo-about is required in CI" >&2
  exit 1
fi

cd "${dist}"
case "${target}" in
  *windows*)
    archive="${name}.zip"
    rm -f "${archive}"
    if command -v 7z >/dev/null; then 7z a -tzip "${archive}" "${name}" >/dev/null
    else zip -qr "${archive}" "${name}"; fi
    ;;
  *)
    archive="${name}.tar.gz"
    tar -czf "${archive}" "${name}"
    ;;
esac

if command -v sha256sum >/dev/null; then sha256sum "${archive}" > "${archive}.sha256"
else shasum -a 256 "${archive}" > "${archive}.sha256"; fi

echo "${dist}/${archive}"
