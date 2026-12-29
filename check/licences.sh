#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
stage=$(cd "$1" && pwd) target=$2 sherpa=$(cd "$3" && pwd) net=$(cd "$4" && pwd)
cd "$(dirname "$0")/.."

cp -r "$sherpa/licences" "$stage"
notice=$sherpa/NOTICE
for part in 'What nr-voice and' 'Qwen3-TTS 12Hz 0.6B Base' 'The five voice samples' 'In the program nr-voice' \
  'In the engine of Voice 4' 'The C and C'; do
  grep -q "^$part" "$notice" || { echo "NOTICE has no part '$part'" >&2; exit 1; }
done
awk '/^Qwen3-TTS 12Hz 0.6B Base/ || /^In the engine of Voice 4/ {skip = 1} /^In the program nr-voice/ || /^The C and C/ {skip = 0} !skip' "$notice" |
  sed -e 's/^What nr-voice and the engine of Voice 4 hold, and what they are given/What nr-voice holds, and what it is given/' \
    -e 's/in LICENSE at the top of the repository/in LICENSE/' \
    -e 's/given out with either program/given out with it/' >"$stage/NOTICE"
runtimes=
case $target in
  *windows*) runtimes="Microsoft's C and C++ runtimes are linked into the programs. The graphics libraries are Windows' own." ;;
  *apple*) runtimes="The C and C++ runtimes and the graphics libraries are macOS's own." ;;
esac
if [ -n "$runtimes" ]; then
  sed "s/^The C and C++ runtimes and the Vulkan loader are the system's.*/$runtimes/" "$stage/NOTICE" >"$stage/NOTICE.new"
  mv "$stage/NOTICE.new" "$stage/NOTICE"
fi
rm "$stage"/licences/{qwen3-tts,spirv-headers,vulkan-hpp}.txt
cp "$net/art/LICENSE" "$stage/licences/pictures.txt"
cp "$net/window/fonts/OFL.txt" "$stage/licences/fonts-OFL.txt"

meta=$(cargo metadata --format-version 1 --locked --filter-platform "$target")
crates=$(cargo tree --locked -p petrunner -p petrunner-window -e normal,no-proc-macro --target "$target" \
  --prefix none -f '{p}' | tr -d '\r' | awk 'NF {sub(/^v/, "", $2); print $1, $2}' | sort -u)
{
  echo "The licence texts of the Rust crates in petrunner and petrunner-window, and of nothing else. Rust's own standard"
  echo "library is linked in too (MIT or Apache-2.0, https://github.com/rust-lang/rust)."
  while read -r name version; do
    IFS=$'\t' read -r manifest licence authors < <(jq -r --arg n "$name" --arg v "$version" \
      '.packages[] | select(.name == $n and .version == $v and .source != null) | [(.manifest_path | gsub("\\\\"; "/")), .license // "see its files", (.authors | join(", ")) ] | @tsv' <<<"$meta" | tr -d '\r') || continue
    printf '\n==== %s-%s: %s, https://crates.io/crates/%s ====\n' "$name" "$version" "$licence" "$name"
    files=()
    while IFS= read -r f; do files+=("$f"); done < <(find "${manifest%/*}" -maxdepth 1 -type f \( -iname 'licen[cs]e*' -o -iname 'copying*' -o -iname 'unlicense*' -o -iname 'notice*' \) | sort)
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
