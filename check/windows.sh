#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
nixed() { nix build --no-link --print-out-paths "nixpkgs#$1" | grep -v -- -man | head -n 1; }
cc=$(nixed pkgsCross.mingwW64.stdenv.cc)/bin/x86_64-w64-mingw32
PATH=$(nixed pkgsCross.mingwW64.stdenv.cc.bintools)/bin:$PATH
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=$cc-gcc CC_x86_64_pc_windows_gnu=$cc-gcc AR_x86_64_pc_windows_gnu=$cc-ar
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L native=$(nixed pkgsCross.mingwW64.windows.pthreads)/lib"
if [ "${1:-build}" = build ]; then
  exec cargo build --release --target x86_64-pc-windows-gnu -p petrunner
fi
export WINEPREFIX=${WINEPREFIX:-${XDG_CACHE_HOME:-$HOME/.cache}/petrunner-wine} WINEDEBUG=-all WINEDLLOVERRIDES='mscoree,mshtml='
unset DISPLAY WAYLAND_DISPLAY
wine=$(nixed wine64)/bin
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=$wine/wine
screen=$(mktemp)
"$(nixed xorg.xorgserver)/bin/Xvfb" -displayfd 3 -screen 0 1280x800x24 -nolisten tcp 3>"$screen" 2>/dev/null &
xvfb=$!
trap '"$wine/wineserver" -k 2>/dev/null || true; kill $compositor $xvfb 2>/dev/null || true; rm -f "$screen"' EXIT
for _ in $(seq 100); do [ -s "$screen" ] && break; sleep 0.1; done
export DISPLAY=:$(cat "$screen")
"$(nixed picom)/bin/picom" --config /dev/null --backend xrender >/dev/null 2>&1 &
compositor=$!
export VK_ICD_FILENAMES=$(nixed mesa)/share/vulkan/icd.d/lvp_icd.x86_64.json
"$wine/wineboot" -i >/dev/null 2>&1
cp -f --no-preserve=mode "$(nixed dejavu_fonts)"/share/fonts/truetype/DejaVuSans*.ttf "$WINEPREFIX/drive_c/windows/Fonts/"
cargo test --release --target x86_64-pc-windows-gnu -p petrunner "${@:2}"
