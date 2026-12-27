#!/usr/bin/env bash
# Build ND104 Studio for Windows and pack "ND104 Studio Setup.exe" with the two programs next to it (+ README) into a
# zip on the Desktop. (Setup copies them; it never carries programs inside itself - that looks like malware to scanners.)
# Also makes the matching signed update file (.nd104update) for people who already have it installed.
#   tools/make-windows-zip.sh ["what's new" for the update file]
# Needs (on Linux, no root): rustup target add x86_64-pc-windows-gnu; llvm-mingw unpacked in ~/.local/opt/llvm-mingw-*
# (https://github.com/mstorsjo/llvm-mingw/releases); and in it a folder gccshim/ holding libunwind.a copied as
# libgcc_eh.a plus an empty libgcc.a (Rust's windows-gnu target asks for libgcc, llvm-mingw has libunwind).
# The update file is signed only if ~/.config/nd104/update_signing_key exists (the author's key, never shared).
set -euo pipefail
cd "$(dirname "$0")/../rust"
L=$(ls -d ~/.local/opt/llvm-mingw-* | tail -1)
export PATH="$L/bin:$PATH"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$L/bin/x86_64-w64-mingw32-clang"
export CC_x86_64_pc_windows_gnu="$L/bin/x86_64-w64-mingw32-clang" CXX_x86_64_pc_windows_gnu="$L/bin/x86_64-w64-mingw32-clang++"
export AR_x86_64_pc_windows_gnu="$L/bin/llvm-ar"
# --remap-path-prefix: the programs carry file paths in their error messages; never the builder's home folder
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L $L/gccshim --remap-path-prefix=$HOME=/build"
T=x86_64-pc-windows-gnu
VER=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
echo "== building ND104 Studio $VER for Windows"
cargo build -q --release --target $T -p nd104-engine -p nd104-studio
OUT=target/$T/release
"$L/bin/llvm-strip" -s "$OUT/nd104.exe" "$OUT/nd104-studio.exe"
echo "== building the installer"
cargo build -q --release --target $T -p nd104-setup
"$L/bin/llvm-strip" -s "$OUT/nd104-setup.exe"
STAGE=$(mktemp -d); trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$STAGE/ND104 Studio $VER"
cp "$OUT/nd104-setup.exe" "$STAGE/ND104 Studio $VER/ND104 Studio Setup.exe"
cp "$OUT/nd104.exe" "$OUT/nd104-studio.exe" "$STAGE/ND104 Studio $VER/"
cp crates/nd104-setup/payload/README.txt "$STAGE/ND104 Studio $VER/README.txt"
DESK=$(xdg-user-dir DESKTOP 2>/dev/null || echo ~/Desktop)
ZIP="$DESK/ND104-Studio-$VER-Windows.zip"
rm -f "$ZIP"
python3 -c 'import os,sys,zipfile
src, out = sys.argv[1], sys.argv[2]
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for root, _, files in os.walk(src):
        for f in files:
            p = os.path.join(root, f); z.write(p, os.path.relpath(p, os.path.dirname(src)))' "$STAGE/ND104 Studio $VER" "$ZIP"
echo "== made $ZIP ($(du -h "$ZIP" | cut -f1))"
if [ -f ~/.config/nd104/update_signing_key ] && [ "$VER" != "1.0.0" ]; then
  U="$DESK/ND104-Studio-$VER-windows.nd104update"
  ./target/release/nd104 update-make "$VER" "${1:-ND104 Studio $VER}" "$OUT" nd104.exe nd104-studio.exe --platform windows-x86_64 --out "$U"
fi
