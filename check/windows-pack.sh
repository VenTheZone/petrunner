#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
programs=$1 voice=$2 sherpa=$3 net=$4 out=$5 target=${6:-x86_64-pc-windows-msvc}
mkdir -p "$out/stage"
rm -rf "$out/stage"/* "$out"/*.zip
cp "$programs"/{petrunner,petrunner-window}.exe "$voice" "$out/stage"
cp "$here"/{LICENSE,README.md,get-voices.ps1,get-voices.cmd} "$out/stage"
bash "$here/check/licences.sh" "$out/stage" "$target" "$sherpa" "$net"
version=$(cd "$here" && cargo metadata --format-version 1 --locked --no-deps | jq -r '.packages[] | select(.name == "petrunner") | .version' | tr -d '\r')
name=petrunner-$version-x86_64-windows.zip
(cd "$out/stage" && python -I -m zipfile -c "../$name" *)
(cd "$out" && sha256sum "$name" | tee "$name.sha256")
