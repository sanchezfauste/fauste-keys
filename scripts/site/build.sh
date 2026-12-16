#!/bin/sh
# Builds the website into <out-dir> (default target/site): the user guide
# under guide/ (English, and each translation of docs/i18n under
# guide/<lang>/), the screenshots under images/, and a start page that
# opens the guide.
#
# FK_SHOTS_DIR names a folder with screenshots taken in each language
# (<lang>/main-screen.png, <lang>/guide/*.png; see
# scripts/site/localized-screenshots.sh): each translated book then shows
# its own, and any it lacks keeps the English one from docs/images.
#
# The guide is built by scripts/site/guide.py (Python 3.11+) with the mdBook
# that scripts/site/mdbook.sh pins.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
out=${1:-$root/target/site}

mdbook=$("$root/scripts/site/mdbook.sh")

# The output folder is replaced. Inside the repository only target/... and
# _site may be; outside it, only a missing or empty folder, or one this
# script built before (it holds the marker file).
marker=.fauste-keys-site
parent=$(cd "$(dirname "$out")" 2>/dev/null && pwd) || {
    echo "build.sh: the parent of $out does not exist" >&2; exit 1; }
abs=${parent%/}/$(basename "$out")
case $abs in
  "$root"/target/?* | "$root"/_site) ;;
  "$root" | "$root"/*)
    echo "build.sh: refusing to replace $out (inside the repository, use target/... or _site)" >&2
    exit 1 ;;
  *)
    case $root/ in
      "$abs"/*) echo "build.sh: refusing to replace $out (a parent of the repository)" >&2; exit 1 ;;
    esac
    if [ -d "$abs" ] && [ ! -f "$abs/$marker" ] && [ -n "$(ls -A "$abs")" ]; then
        echo "build.sh: refusing to replace $out (not empty and not built by this script)" >&2
        exit 1
    fi ;;
esac
case $abs in
  */. | */..) echo "build.sh: refusing to replace $out" >&2; exit 1 ;;
esac
rm -rf "$abs"
mkdir -p "$abs"
out=$abs
: > "$out/$marker"

# The guide: English in guide/, each translation of docs/i18n in guide/<lang>/.
python3 "$root/scripts/site/guide.py" build "$mdbook" "$out/guide"
mkdir -p "$out/images"
cp -R "$root"/docs/images/. "$out/images/"
if [ -n "${FK_SHOTS_DIR:-}" ]; then
    python3 "$root/scripts/site/guide.py" images "$out" "$FK_SHOTS_DIR"
fi

# The start page opens the guide, which moves on to the visitor's language.
cat > "$out/index.html" <<'HTML'
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Fauste Keys</title>
<meta http-equiv="refresh" content="0; url=guide/">
<link rel="canonical" href="guide/">
</head>
<body>
<p><a href="guide/">Fauste Keys — User guide</a></p>
</body>
</html>
HTML

echo "Site built in $out"
