#!/usr/bin/env bash
set -euo pipefail
have=${1:+$(realpath "$1")}
said=${2:+$(realpath "$2")}
cd "$(dirname "$0")"
version=2.0.4
[ "$(uname -sm)" = "Linux x86_64" ] || { echo "no sum is pinned for $(uname -sm)" >&2; exit 1; }
name=sherpa-onnx-v$version-linux-x64-static-lib
sum=26b2dcc7d07885bf3d0662c656bd6f8bdd24f83dad024fead68b1571aba052ed
tmp=$(mktemp -d ./tmp.XXXXXX)
trap 'rm -rf "$tmp"' EXIT
if [ -n "$have" ]; then cp "$have" "$tmp/lib.tar.bz2"
else curl -fL --retry 3 -o "$tmp/lib.tar.bz2" "https://github.com/k2-fsa/sherpa-onnx/releases/download/v$version/$name.tar.bz2"; fi
echo "$sum  $tmp/lib.tar.bz2" | sha256sum -c -
if [ -n "$said" ]; then cp "$said" "$tmp/notices.txt"
else curl -fL --retry 3 -o "$tmp/notices.txt" https://raw.githubusercontent.com/microsoft/onnxruntime/v1.28.2/ThirdPartyNotices.txt; fi
echo "0e07b95f3a8d6230037707c5c4a2b554d12c4cb67369669ac255635528ffcee2  $tmp/notices.txt" | sha256sum -c -
tar -xjf "$tmp/lib.tar.bz2" -C "$tmp"
rm -rf sherpa-onnx
cp -r NOTICE licences "$tmp/$name"
cp "$tmp/notices.txt" "$tmp/$name/licences/onnxruntime-third-party-notices.txt"
mv "$tmp/$name" sherpa-onnx
