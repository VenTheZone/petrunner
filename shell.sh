#!/usr/bin/env bash
set -euo pipefail
exec nix shell nixpkgs#gcc nixpkgs#pkg-config nixpkgs#cmake -c bash -c '
P=$(nix build --no-link --print-out-paths nixpkgs#{wayland,libxkbcommon,libxcb,vulkan-loader,fontconfig,freetype,libGL,alsa-lib}{.out,.dev} 2>/dev/null | sort -u)
for p in $P; do [ -d $p/lib/pkgconfig ] && PKG_CONFIG_PATH=$p/lib/pkgconfig:${PKG_CONFIG_PATH:-}; [ -d $p/lib ] && L=$p/lib:${L:-}; done
export PKG_CONFIG_PATH LD_LIBRARY_PATH=$L:/run/opengl-driver/lib LIBRARY_PATH=$L; exec "$@"' -- "$@"
