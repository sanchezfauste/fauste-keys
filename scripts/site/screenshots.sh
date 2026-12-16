#!/usr/bin/env bash
# Takes the screenshots of the README and the user guide from a scripted
# scene:
#
#   scripts/site/screenshots.sh [--lang <locale>] [--out <dir>]
#
#   --lang  the interface language, a locale tag of crates/fk-app/locales
#           (default en-US); the scene's own text (styles, songs, lyrics,
#           registrations) stays
#   --out   where the images go: <dir>/main-screen.png and <dir>/guide/*.png
#           (default docs/images, the committed English set)
#
# The scene is `crates/fk-app/tests/it/screenshots.rs`: the real interface
# on a fake controller whose snapshot the test writes (a style playing, a
# song with lyrics, registrations, a setlist, the style editor…), driven by
# clicks on the labels of the chosen language and rendered off screen with
# wgpu (feature `screenshots`). No audio device, MIDI port or display is
# needed; a GPU or a software Vulkan driver (Mesa's lavapipe) is. With
# ImageMagick installed, each image is reduced to an 8-bit palette, which
# keeps the files small; the flat interface looks the same.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
lang=en-US
out=
while [[ $# -gt 0 ]]; do
    case $1 in
        --lang) lang=${2:?--lang needs a locale}; shift 2 ;;
        --out) out=${2:?--out needs a folder}; shift 2 ;;
        *) echo "usage: screenshots.sh [--lang <locale>] [--out <dir>]" >&2; exit 2 ;;
    esac
done

[[ -f $root/crates/fk-app/locales/$lang/main.ftl ]] \
    || { echo "screenshots.sh: unknown locale $lang (see crates/fk-app/locales)" >&2; exit 2; }

images=${out:-$root/docs/images}
mkdir -p "$images"
images=$(cd "$images" && pwd)

# The scene writes into a fresh folder, so an image the scene no longer
# takes never lingers in the output.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

FK_SHOTS_LANG=$lang FK_SHOTS_OUT=$work \
    cargo test -p fk-app --features screenshots --test it screenshots:: \
    -- --test-threads 1 >&2

if command -v convert >/dev/null; then
    while IFS= read -r png; do
        convert "$png" -strip -dither None -colors 256 "PNG8:$png"
    done < <(find "$work" -name '*.png' -type f)
else
    echo "screenshots.sh: ImageMagick not found; the images keep full colour" >&2
fi

mkdir -p "$images/guide"
cp "$work/main-screen.png" "$images/"
cp "$work"/guide/*.png "$images/guide/"
echo "screenshots.sh: $(find "$work" -name '*.png' | wc -l) images ($lang) in $images" >&2
