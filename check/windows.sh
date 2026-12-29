#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[ -n "${IN_SHELL:-}" ] || exec env IN_SHELL=1 ./shell.sh check/windows.sh "$@"
nixed() { nix build --no-link --print-out-paths "nixpkgs#$1" | grep -v -- -man | head -n 1; }
cc=$(nixed pkgsCross.mingwW64.stdenv.cc)/bin/x86_64-w64-mingw32
PATH=$(dirname "$cc"):$(nixed pkgsCross.mingwW64.stdenv.cc.bintools)/bin:$PATH
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=$cc-gcc CC_x86_64_pc_windows_gnu=$cc-gcc AR_x86_64_pc_windows_gnu=$cc-ar
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L native=$(nixed pkgsCross.mingwW64.windows.pthreads)/lib"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/target}
target=x86_64-pc-windows-gnu

cargo fetch --locked --quiet
renderer=(gpui_renderer_d3d11 "$(grep -A1 '^name = "gpui_renderer_d3d11"$' Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p')")
hlsl=$(echo "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"${renderer[0]}-${renderer[1]}"/src/shaders.hlsl)
export GPUI_SHADERS_DIR=$CARGO_TARGET_DIR/shaders-${renderer[1]}
mkdir -p "$GPUI_SHADERS_DIR"
vkd3d=$(nix build --no-link --print-out-paths 'nixpkgs#vkd3d^out')/bin/vkd3d-compiler
for module in quad opaque_quad shadow path_tile underline monochrome_sprite subpixel_sprite polychrome_sprite; do
  for stage in vertex:vs fragment:ps; do
    "$vkd3d" -x hlsl -b dxbc-tpf -p "${stage#*:}_4_1" -e "${module}_${stage%:*}" -o "$GPUI_SHADERS_DIR/${module}_${stage#*:}.cso" "$hlsl"
  done
done

cargo build --release --locked --target $target -p petrunner -p petrunner-window
if [ "${1:-build}" = build ]; then
  net=netrunner
  [ -d $net ] || net=../netrunner
  net=$(cd $net && pwd -P)
  [ -d "$net/voice/sherpa-onnx-windows-gnu" ] || "$net/voice/get-lib.sh" windows-gnu
  cd "$net"
  SHERPA_ONNX_LIB_DIR=$net/voice/sherpa-onnx-windows-gnu/lib exec cargo build --release --locked --target $target -p nr-voice
fi
export WINEPREFIX=${WINEPREFIX:-${XDG_CACHE_HOME:-$HOME/.cache}/petrunner-wine} WINEDEBUG=-all WINEDLLOVERRIDES='mscoree,mshtml='
export PULSE_SERVER=disabled: DBUS_SESSION_BUS_ADDRESS=disabled:
unset DISPLAY WAYLAND_DISPLAY
wine=$(nixed wine64)/bin
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=$wine/wine
screen=$(mktemp)
"$(nixed xorg.xorgserver)/bin/Xvfb" -displayfd 3 -screen 0 1280x800x24 -nolisten tcp 3>"$screen" 2>/dev/null &
xvfb=$!
compositor=
trap '"$wine/wineserver" -k 2>/dev/null || true; kill $compositor $xvfb 2>/dev/null || true; rm -f "$screen"' EXIT
for _ in $(seq 100); do [ -s "$screen" ] && break; sleep 0.1; done
export DISPLAY=:$(cat "$screen")
"$(nixed picom)/bin/picom" --config /dev/null --backend xrender >/dev/null 2>&1 &
compositor=$!
export VK_ICD_FILENAMES=$(nixed mesa)/share/vulkan/icd.d/lvp_icd.x86_64.json
"$wine/wineboot" -i >/dev/null 2>&1
"$wine/wine" reg add 'HKCU\Software\Wine\Drivers' /v Audio /d '' /f >/dev/null
cp -f --no-preserve=mode "$(nixed dejavu_fonts)"/share/fonts/truetype/DejaVuSans*.ttf "$WINEPREFIX/drive_c/windows/Fonts/"
cargo test --release --locked --target $target -p petrunner -p petrunner-window --features petrunner/stand-in-mic "${@:2}"
