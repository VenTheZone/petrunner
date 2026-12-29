#!/usr/bin/env bash
set -euo pipefail

version=0.1.0
url=https://github.com/VenTheZone/petrunner/releases/download/v$version/petrunner-$version-x86_64-linux.tar.gz
sha256=f8a8c16914177f2ddfe10bd41c54d6a2e974d0b5228a6cd3db25a019ecaf9a11
size='about 47 MB'
licences='Code MIT. Pictures CC BY-NC-SA 4.0, non-commercial. Fan-made, not from DeepSeek.'
nixos=/etc/NIXOS

data=${XDG_DATA_HOME:-}
[[ $data == /* ]] || data=$HOME/.local/share
base=$data/petrunner
own="On NixOS the download does not start as it is: build Petrunner yourself and link the program to $base/local/petrunner (see the plugin's README)."
die() { echo "$1" >&2; exit 1; }
find_her() {
  local p
  for p in "$base/local/petrunner" "$base/$version/petrunner"; do
    if [ -f "$p" ] && [ -x "$p" ]; then printf '%s\n' "$p"; return; fi
  done
  return 1
}

case ${1:-} in
  find) find_her ;;
  info)
    [ ! -e "$nixos" ] || { echo "$own"; exit 3; }
    [ -n "$sha256" ] || { echo "No download is published yet. Build Petrunner yourself and link the program to $base/local/petrunner (see the plugin's README)."; exit 3; }
    echo "Petrunner $version for x86_64 Linux, $size, from $url into $base/$version. $licences" ;;
  install)
    [ ! -e "$nixos" ] || find_her >/dev/null || die "$own"
    [ -n "$sha256" ] || die "No download is published yet."
    ! find_her >/dev/null || exit 0
    mkdir -p "$base"
    find "$base" -maxdepth 1 -name '.new.*' -mmin +60 -exec rm -rf {} +
    new=$(mktemp -d "$base/.new.XXXXXX")
    trap 'rm -rf "$new"' EXIT
    curl -fsSL --proto "=${url%%:*}" --proto-redir "=${url%%:*}" --max-filesize 100000000 --max-time 540 -o "$new/archive" "$url" 2>/dev/null || die "The download failed. Nothing was installed."
    echo "$sha256  $new/archive" | sha256sum -c --status || die "The download has the wrong SHA-256. Nothing was installed."
    mkdir "$new/program"
    tar -xzf "$new/archive" -C "$new/program" 2>/dev/null && [ -x "$new/program/petrunner" ] || die "The archive holds no program. Nothing was installed."
    mv -T "$new/program" "$base/$version" 2>/dev/null || { find_her >/dev/null && exit 0; die "$base/$version is in the way. Remove it and try again."; } ;;
  *) die "usage: get.sh find|info|install" ;;
esac
