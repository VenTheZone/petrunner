#!/usr/bin/env bash
set -euo pipefail
system=$(uname -sm)
into=sherpa-onnx
if [ "${1:-}" = windows-gnu ]; then system=windows-gnu; into=sherpa-onnx-windows-gnu; shift; fi
have=${1:+$(realpath "$1")}
said=${2:+$(realpath "$2")}
cd "$(dirname "$0")"
version=2.0.4
case $system in
  "Darwin arm64") name=sherpa-onnx-v$version-osx-arm64-static-lib; sum=9ad41dac6b0dec78a6750a494eb596c9eadce91e0f232bfe1b361b1ced7cd25e ;;
  "Linux x86_64") name=sherpa-onnx-v$version-linux-x64-static-lib; sum=26b2dcc7d07885bf3d0662c656bd6f8bdd24f83dad024fead68b1571aba052ed ;;
  MINGW*x86_64|MSYS*x86_64) name=sherpa-onnx-v$version-win-x64-static-MT-Release-lib; sum=e20324f24f74efd6977b7b17bd21f0304e019c49f57f03fc81b40302c29a2be3 ;;
  windows-gnu) name=sherpa-onnx-v$version-win-x64-shared-MT-Release-lib; sum=895a0160132486804490370626028fc97eac9c2fa3fcf6284b838ebbe4d15050 ;;
  *) echo "no sum is pinned for $system" >&2; exit 1 ;;
esac
check() { if command -v sha256sum >/dev/null; then sha256sum -c -; else shasum -a 256 -c -; fi; }
tmp=$(mktemp -d ./tmp.XXXXXX)
trap 'rm -rf "$tmp"' EXIT
if [ -n "$have" ]; then cp "$have" "$tmp/lib.tar.bz2"
else curl -fL --retry 3 -o "$tmp/lib.tar.bz2" "https://github.com/k2-fsa/sherpa-onnx/releases/download/v$version/$name.tar.bz2"; fi
echo "$sum  $tmp/lib.tar.bz2" | check
if [ -n "$said" ]; then cp "$said" "$tmp/notices.txt"
else curl -fL --retry 3 -o "$tmp/notices.txt" https://raw.githubusercontent.com/microsoft/onnxruntime/v1.28.2/ThirdPartyNotices.txt; fi
echo "0e07b95f3a8d6230037707c5c4a2b554d12c4cb67369669ac255635528ffcee2  $tmp/notices.txt" | check
tar -xjf "$tmp/lib.tar.bz2" -C "$tmp"
rm -rf "$into"
cp -r NOTICE licences "$tmp/$name"
cp "$tmp/notices.txt" "$tmp/$name/licences/onnxruntime-third-party-notices.txt"
mv "$tmp/$name" "$into"
