#!/usr/bin/env bash
set -euo pipefail

sherpa=https://github.com/k2-fsa/sherpa-onnx/releases/download
ears=sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8
light=sherpa-onnx-supertonic-3-tts-int8-2026-05-11
ears_url=$sherpa/asr-models/$ears.tar.bz2
ears_sha=32138e576b4f074155bb3c51f3a7c242c741948b5fce2c6e670cfbf43ccd4775
light_url=$sherpa/tts-models/$light.tar.bz2
light_sha=82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427
voice4_url=https://github.com/VenTheZone/petrunner/releases/download/v0.1.0/petrunner-voice4-1-x86_64-linux.tar.gz
voice4_sha=ac554d22d3802317235ce8a6de697f5922e0120fc71a91a9a6695fd52e98ab1a
ears_mb=(483 662)
light_mb=(129 146)
voice4_mb=(921 993)

die() { echo "$1" >&2; exit 1; }
mac=
[ "$(uname -s)" != Darwin ] || mac=1
if [ -n "$mac" ]; then sum=(shasum -a 256); else sum=(sha256sum); fi
yes= voice4=
for arg; do
  case $arg in
    --yes) yes=1 ;;
    voice4) voice4=1 ;;
    *) die "usage: get-voices.sh [voice4] [--yes]" ;;
  esac
done
data=${XDG_DATA_HOME:-}
[[ $data == /* ]] || data=${HOME:?}/.local/share
base=$data/netrunner

if [ -n "$voice4" ] && [ -n "$mac" ]; then echo "Voice 4 is for Linux only."; voice4=; fi
if [ -n "$voice4" ] && [ -z "$voice4_sha" ]; then echo "Voice 4 is not published yet."; voice4=; fi
load=()
for one in ears light ${voice4:+voice4}; do
  case $one in
    ears) dir=$base/speech/$ears ;;
    light) dir=$base/speech/$light ;;
    voice4) dir=$base/voice4 ;;
  esac
  if [ -e "$dir" ] || [ -L "$dir" ]; then echo "Already there, left as it is: $dir"; else load+=("$one"); fi
done
[ ${#load[@]} -gt 0 ] || { echo "Nothing to load."; exit 0; }

echo "This loads:"
download=0 disk=0 largest=0
for one in "${load[@]}"; do
  eval "mb=(\"\${${one}_mb[@]}\")"
  download=$((download + mb[0])) disk=$((disk + mb[1]))
  ((mb[0] <= largest)) || largest=${mb[0]}
  size="${mb[0]} MB to download, ${mb[1]} MB on disk"
  case $one in
    ears) printf '\n- Parakeet v2, with which she hears you. %s.\n  By NVIDIA, licence CC BY 4.0. From %s\n  into %s\n' "$size" "$ears_url" "$base/speech/$ears" ;;
    light) printf '\n- Supertonic 3, the voice Light. %s.\n  By Supertone, licence OpenRAIL-M: it has rules of use, which hold for you too\n  (https://huggingface.co/Supertone/supertonic-3). From %s\n  into %s\n' "$size" "$light_url" "$base/speech/$light" ;;
    voice4) printf '\n- Voice 4. %s.\n  Model: Qwen3-TTS by the Qwen team (Apache-2.0). Engine: qwentts.cpp and ggml (MIT).\n  Voice samples: by VenTheZone, CC BY-NC-SA 4.0 (non-commercial).\n  Please do not use her voice to deceive anyone.\n  It needs a graphics card with Vulkan and about 1 GB of its memory.\n  From %s\n  into %s\n' "$size" "$voice4_url" "$base/voice4" ;;
  esac
done
printf '\nTogether %s MB to download, %s MB on disk.\n' "$download" "$disk"

need=(curl tar gzip "${sum[0]}")
[[ " ${load[*]} " != *" ears "* && " ${load[*]} " != *" light "* ]] || need+=(bzip2)
for tool in "${need[@]}"; do command -v "$tool" >/dev/null || die "Please install $tool first. Nothing was loaded."; done
for one in "${load[@]}"; do
  if [ "$one" = voice4 ]; then at=$base; else at=$base/speech; fi
  while [ ! -d "$at" ]; do at=$(dirname "$at"); done
  free=$(df -Pk "$at" | awk 'NR == 2 {print int($4 / 1000)}')
  ((free >= disk + largest)) || die "Not enough disk space in $at: $((disk + largest)) MB needed, $free MB free. Nothing was loaded."
done

if [ -z "$yes" ]; then
  [ -t 0 ] || die "Not asked without a terminal. Nothing was loaded. With --yes it loads without asking."
  read -r -p 'Load them? [y/N] ' answer || answer=
  [[ $answer == [yY] || $answer == [yY][eE][sS] ]] || { echo "Nothing was loaded."; exit 0; }
fi

new=
trap '[ -z "$new" ] || rm -rf "$new"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
progress=-sS
[ ! -t 2 ] || progress=--progress-bar
for one in "${load[@]}"; do
  case $one in
    ears) name="Parakeet" dir=$base/speech/$ears inside=$ears key=tokens.txt ;;
    light) name="Light" dir=$base/speech/$light inside=$light key=voice.bin ;;
    voice4) name="Voice 4" dir=$base/voice4 inside= key=libnr-voice4.so ;;
  esac
  eval "url=\$${one}_url sha=\$${one}_sha mb=(\"\${${one}_mb[@]}\")"
  mkdir -p "${dir%/*}"
  new=$(mktemp -d "${dir%/*}/.new.XXXXXX")
  echo "Loading $name ..."
  curl -fL $progress --proto "=${url%%:*}" --proto-redir "=${url%%:*}" --max-filesize $(((mb[0] + 50) * 1000000)) \
    --speed-limit 1000 --speed-time 120 -o "$new/archive" "$url" || die "The download of $name failed. It was not installed."
  echo "$sha  $new/archive" | "${sum[@]}" -c --status || die "The download of $name has the wrong SHA-256. It was not installed."
  mkdir "$new/files"
  tar -xf "$new/archive" -C "$new/files" --no-same-owner && [ -f "$new/files/$inside/$key" ] || die "$name could not be unpacked. It was not installed."
  if [ -n "$mac" ]; then
    perl -e 'rename($ARGV[0], $ARGV[1]) or exit 1' -- "$new/files/${inside:-.}" "$dir" 2>/dev/null || true
  else
    mv -n -T "$new/files/$inside" "$dir" || true
  fi
  [ -e "$dir" ] || die "$name could not be put into $dir."
  rm -rf "$new"
  new=
done
echo "Done. Switch her voice on in her settings window, or: petrunner voice on"
