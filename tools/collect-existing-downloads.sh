#!/usr/bin/env bash
# One-time helper for .github/workflows/publish-existing-downloads.yml: takes the downloads that used to be stored in
# this repository out of its history and sorts them by version, ready to attach to GitHub Releases.
#   tools/collect-existing-downloads.sh <commit that has the files> <output folder>
set -euo pipefail
OLD=$1 OUT=$2
mkdir -p "$OUT/1.0.4" "$OUT/1.0.14"
OUT=$(cd "$OUT" && pwd)
get() { git show "$OLD:$1" > "$2"; }

for f in Windows.zip Linux-x86_64.tar.gz windows.nd104update linux.nd104update; do
  get "ND104-Studio-1.0.4-$f" "$OUT/1.0.4/ND104-Studio-1.0.4-$f"
done
for f in Linux-x86_64.tar.gz windows.nd104update linux.nd104update; do
  get "ND104-Studio-1.0.14-$f" "$OUT/1.0.14/ND104-Studio-1.0.14-$f"
done

# The 1.0.14 Windows programs were uploaded one by one. Setup needs them side by side, so pack them in one zip with the
# same layout as tools/make-windows-zip.sh.
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
DIR="$TMP/ND104 Studio 1.0.14"
mkdir "$DIR"
get "ND104 Studio Setup.exe" "$DIR/ND104 Studio Setup.exe"
get nd104.exe "$DIR/nd104.exe"
get README.txt "$DIR/README.txt"
get nd104-studio.zip "$TMP/nd104-studio.zip"
unzip -q "$TMP/nd104-studio.zip" nd104-studio.exe -d "$DIR"
(cd "$TMP" && zip -q -r "$OUT/1.0.14/ND104-Studio-1.0.14-Windows.zip" "ND104 Studio 1.0.14")

for v in 1.0.4 1.0.14; do (cd "$OUT/$v" && sha256sum ND104-Studio-* > SHA256SUMS.txt); done
