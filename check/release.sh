#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
umask 022

if [ "${1:-}" != --inside ]; then
  here=$(cd "$(dirname "$0")/.." && pwd)
  net=$(cd "$here/netrunner" && pwd -P)
  out=${XDG_CACHE_HOME:-$HOME/.cache}/nr-target/petrunner-portable
  mkdir -p "$out"
  rm -rf "$out/src"
  mkdir -p "$out/src/petrunner" "$out/src/netrunner" "$out/context"
  git -C "$here" archive HEAD | tar -x -C "$out/src/petrunner"
  git -C "$net" archive HEAD | tar -x -C "$out/src/netrunner"
  rm -rf "$out/voice4files"
  rm -f "$out"/petrunner-voice4-*.tar.gz
  if [ -n "${VOICE4_FILES:-}" ]; then
    mkdir "$out/voice4files"
    for f in qwen-talker-0.6b-base-Q4_K_M-fine8.gguf qwen-tokenizer-12hz-Q4_K_M.gguf {calm,cheeky,happy,sorry,surprised}.json \
      LICENSE-ggml LICENSE-qwentts.cpp LICENSE-Qwen3-TTS NOTICE; do
      cp "$VOICE4_FILES/$f" "$out/voice4files/"
    done
  else
    echo "VOICE4_FILES is not set: no archive of Voice 4 is made."
  fi
  echo "petrunner $(git -C "$here" rev-parse --short HEAD), netrunner $(git -C "$net" rev-parse --short HEAD)"
  podman build --network=pasta:--ipv4-only -t petrunner-release -f "$here/check/release.Containerfile" "$out/context"
  podman run --rm --network=pasta:--ipv4-only --memory 8g --cpus 8 -e SOURCE_DATE_EPOCH="$(git -C "$here" log -1 --format=%ct)" \
    -v "$out/src:/src:ro" -v "$out:/target" petrunner-release bash /src/petrunner/check/release.sh --inside
  for f in "$out"/stage/{petrunner,petrunner-window,nr-voice} "$out/voice4/libnr-voice4.so"; do
    if grep -a -q -F -e "$HOME" -e /nix/store -e "/${USER:-$(id -un)}/" "$f"; then echo "a path of this PC is in $f" >&2; exit 1; fi
  done
  for f in "$out"/voice4files/*; do
    [ -e "$f" ] || continue
    if grep -a -r -q -F -e "$HOME" -e /nix/store "$f"; then echo "a path of this PC is in $f" >&2; exit 1; fi
  done
  rm -rf "$out/voice4files"
  ls -l "$out"/*.tar.gz
  (cd "$out" && sha256sum ./*.tar.gz)
  exit
fi

export CARGO_HOME=/target/cargo CARGO_BUILD_JOBS=8 JOBS=8 TAR_OPTIONS=--no-same-owner
export RUSTFLAGS="--remap-path-prefix=/target/cargo/registry/src=crates --remap-path-prefix=/src=."
export CFLAGS=-ffile-prefix-map=/target/cargo=cargo CXXFLAGS=-ffile-prefix-map=/target/cargo=cargo

rm -rf /target/voice /target/stage /target/voice4
cp -r /src/netrunner/voice /target/voice
/target/voice/get-lib.sh
/target/voice/get-engine.sh
mv /target/voice/qwentts /target/voice4

CARGO_TARGET_DIR=/target/petrunner cargo build --release --locked --manifest-path /src/petrunner/Cargo.toml -p petrunner -p petrunner-window
SHERPA_ONNX_LIB_DIR=/target/voice/sherpa-onnx/lib CARGO_PROFILE_RELEASE_STRIP=true CARGO_TARGET_DIR=/target/netrunner \
  cargo build --release --locked --manifest-path /src/netrunner/Cargo.toml -p nr-voice

stage=/target/stage
mkdir "$stage"
cp /target/petrunner/release/{petrunner,petrunner-window} /target/netrunner/release/nr-voice "$stage"
cp /src/petrunner/{LICENSE,README.md,get-voices.sh} "$stage"
cp -r /target/voice/sherpa-onnx/licences "$stage"
notice=/target/voice/sherpa-onnx/NOTICE
for part in 'What nr-voice and' 'Qwen3-TTS 12Hz 0.6B Base' 'The five voice samples' 'In the program nr-voice' \
  'In the engine of Voice 4' 'The C and C'; do
  grep -q "^$part" "$notice" || { echo "NOTICE has no part '$part'" >&2; exit 1; }
done
awk '/^Qwen3-TTS 12Hz 0.6B Base/ || /^In the engine of Voice 4/ {skip = 1} /^In the program nr-voice/ || /^The C and C/ {skip = 0} !skip' "$notice" |
  sed -e 's/^What nr-voice and the engine of Voice 4 hold, and what they are given/What nr-voice holds, and what it is given/' \
    -e 's/in LICENSE at the top of the repository/in LICENSE/' \
    -e 's/given out with either program/given out with it/' >"$stage/NOTICE"
rm "$stage"/licences/{qwen3-tts,spirv-headers,vulkan-hpp}.txt
cp /src/netrunner/art/LICENSE "$stage/licences/pictures.txt"
cp /src/netrunner/window/fonts/OFL.txt "$stage/licences/fonts-OFL.txt"

cd /src/petrunner
meta=$(cargo metadata --format-version 1 --locked --filter-platform x86_64-unknown-linux-gnu)
crates=$(cargo tree --locked -p petrunner -p petrunner-window -e normal,no-proc-macro --target x86_64-unknown-linux-gnu \
  --prefix none -f '{p}' | awk 'NF {sub(/^v/, "", $2); print $1, $2}' | sort -u)
{
  echo "The licence texts of the Rust crates in petrunner and petrunner-window, and of nothing else. Rust's own standard"
  echo "library is linked in too (MIT or Apache-2.0, https://github.com/rust-lang/rust)."
  while read -r name version; do
    IFS=$'\t' read -r manifest licence authors < <(jq -r --arg n "$name" --arg v "$version" \
      '.packages[] | select(.name == $n and .version == $v) | [.manifest_path, .license // "see its files", (.authors | join(", ")) ] | @tsv' <<<"$meta")
    [[ $manifest == /target/* ]] || continue
    printf '\n==== %s-%s: %s, https://crates.io/crates/%s ====\n' "$name" "$version" "$licence" "$name"
    mapfile -t files < <(find "${manifest%/*}" -maxdepth 1 -type f \( -iname 'licen[cs]e*' -o -iname 'copying*' -o -iname 'unlicense*' -o -iname 'notice*' \) | sort)
    if [ ${#files[@]} -gt 0 ]; then
      for f in "${files[@]}"; do printf '\n-- %s\n' "${f##*/}"; cat "$f"; done
    elif [[ $licence == *Apache-2.0* ]]; then
      echo "The crate ships no licence file. It is used under Apache-2.0, see apache-2.0.txt. Authors: ${authors:-not named}"
    elif [[ $licence == MIT ]]; then
      printf 'The crate ships no licence file. The MIT licence:\n\nCopyright (c) %s\n\n' "${authors:-the authors of $name}"
      sed -n '/^Permission is hereby granted/,$p' LICENSE
    else
      echo "no licence text for $name $version ($licence)" >&2; exit 1
    fi
  done <<<"$crates"
} >"$stage/licences/petrunner-rust-crates.txt"

for f in "$stage"/{petrunner,petrunner-window,nr-voice} /target/voice4/libnr-voice4.so; do
  echo "== ${f##*/}"
  objdump -p "$f" | awk '$1 == "NEEDED" {print "needs " $2}'
  objdump -T "$f" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1
done

chmod -R u=rwX,go=rX "$stage"
version=$(jq -r '.packages[] | select(.name == "petrunner") | .version' <<<"$meta")
pack() { tar -C "$1" --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$2" --format=gnu -c .; }
pack "$stage" "$SOURCE_DATE_EPOCH" | gzip -n -9 >"/target/petrunner-$version-x86_64-linux.tar.gz"

four=/target/voice4files
if [ -d "$four" ]; then
  {
    cat "$four/NOTICE"
    echo
    awk '/^The five voice samples/ || /^In the engine of Voice 4/ {take = 1} /^In the program nr-voice/ {take = 0} take' "$notice" |
      sed 's/given out with either program/given out with it/'
  } >"$four/notice.new"
  mv "$four/notice.new" "$four/NOTICE"
  cp /target/voice4/libnr-voice4.so "$four"
  mkdir "$four/licences"
  cp /target/voice/sherpa-onnx/licences/{spirv-headers,vulkan-hpp}.txt "$four/licences"
  chmod -R u=rwX,go=rX "$four"
  pack "$four" 0 | gzip -n >/target/petrunner-voice4-1-x86_64-linux.tar.gz
fi
