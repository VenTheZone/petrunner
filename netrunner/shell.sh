#!/usr/bin/env bash
set -euo pipefail
exec nix shell nixpkgs#gcc nixpkgs#pkg-config nixpkgs#cmake nixpkgs#gnumake nixpkgs#shaderc -c bash -c '
P=$(nix build --no-link --print-out-paths nixpkgs#{wayland,libxkbcommon,libxcb,vulkan-loader,fontconfig,freetype,libGL}{.out,.dev} nixpkgs#{vulkan-headers,spirv-headers} 2>/dev/null | sort -u)
for p in $P; do [ -d $p/lib/pkgconfig ] && PKG_CONFIG_PATH=$p/lib/pkgconfig:${PKG_CONFIG_PATH:-}; [ -d $p/lib ] && L=$p/lib:${L:-}; CMAKE_PREFIX_PATH=$p:${CMAKE_PREFIX_PATH:-}; done
export PKG_CONFIG_PATH CMAKE_PREFIX_PATH LD_LIBRARY_PATH=$L:/run/opengl-driver/lib LIBRARY_PATH=$L; exec "$@"' -- "$@"
