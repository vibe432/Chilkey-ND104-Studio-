#!/usr/bin/env bash
# Adds the update file for every folder in docs/releases/signed (v<version>-windows, v<version>-linux) to its release:
# the release's own programs + the author's signature. Files that are already there are left alone.
# Needs gh with write access; GitHub runs it (.github/workflows/signed-updates.yml).
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
for dir in docs/releases/signed/v*-*; do
  name=$(basename "$dir"); tag=${name%-*}; os=${name##*-}; ver=${tag#v}
  out="ND104-Studio-$ver-$os.nd104update"
  if gh release view "$tag" --json assets --jq '.assets[].name' | grep -qxF "$out"; then echo "$out is already there"; continue; fi
  mkdir "$work/$name"
  case $os in
    windows) gh release download "$tag" -D "$work" -p "ND104-Studio-$ver-Windows.zip"
             unzip -q "$work/ND104-Studio-$ver-Windows.zip" -d "$work/$name" ;;
    linux)   gh release download "$tag" -D "$work" -p "ND104-Studio-$ver-Linux-x86_64.tar.gz"
             tar xzf "$work/ND104-Studio-$ver-Linux-x86_64.tar.gz" -C "$work/$name" ;;
    *)       echo "unknown system in $name"; exit 1 ;;
  esac
  python3 tools/pack-signed-update.py "$dir" "$work/$name"/* "$work/$out"
  gh release upload "$tag" "$work/$out"
done
