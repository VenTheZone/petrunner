#!/usr/bin/env bash
set -euo pipefail

version=0.3.0
url=https://github.com/VenTheZone/petrunner/releases/download/v$version/petrunner-$version-x86_64-linux.tar.gz
sha256=a01649ece8defd27c17f54de5a8571eea9215b37dbbd1fbe2f5177c55e1c1e58
size='about 47 MB'
system='x86_64 Linux'
program=petrunner
mac_url=https://github.com/VenTheZone/petrunner/releases/download/v$version/petrunner-$version-aarch64-macos.zip
mac_sha256=1f6b943c9bddbcb15e30fdb952d40bc63e8f416b54aeb1aa2fc8ccd5b60eba4e
mac_size='about 35 MB'
mac=
[ "$(uname -s)" != Darwin ] || mac=1
if [ -n "$mac" ]; then
  url=$mac_url sha256=$mac_sha256 size=$mac_size
  system='a Mac with an Apple chip'
  program=Petrunner.app/Contents/MacOS/petrunner
  [ "$(uname -m)" = arm64 ] || sha256=
fi
licences='Code MIT. Pictures CC BY-NC-SA 4.0, non-commercial. Fan-made, not from DeepSeek.'
nixos=/etc/NIXOS

data=${XDG_DATA_HOME:-}
[[ $data == /* ]] || data=$HOME/.local/share
base=$data/petrunner
own="On NixOS the download does not start as it is: build Petrunner yourself and link the program to $base/local/petrunner (see the plugin's README)."
none='No download is published yet.'
[ -z "$mac" ] || [ "$(uname -m)" = arm64 ] || none='There is no download for a Mac with an Intel chip.'
die() { echo "$1" >&2; exit 1; }
find_her() {
  local p
  for p in "$base/local/petrunner" "$base/$version/$program"; do
    if [ -f "$p" ] && [ -x "$p" ]; then printf '%s\n' "$p"; return; fi
  done
  return 1
}

case ${1:-} in
  find) find_her ;;
  info)
    [ ! -e "$nixos" ] || { echo "$own"; exit 3; }
    [ -n "$sha256" ] || { echo "$none Build Petrunner yourself and link the program to $base/local/petrunner (see the plugin's README)."; exit 3; }
    if [ -n "$mac" ]; then entry=; else entry=", with an entry in your app launcher"; fi
    echo "Petrunner $version for $system, $size, from $url into $base/$version$entry. $licences" ;;
  install)
    [ ! -e "$nixos" ] || find_her >/dev/null || die "$own"
    [ -n "$sha256" ] || die "$none"
    ! find_her >/dev/null || exit 0
    mkdir -p "$base"
    find "$base" -maxdepth 1 -name '.new.*' -mmin +60 -exec rm -rf {} +
    new=$(mktemp -d "$base/.new.XXXXXX")
    trap 'rm -rf "$new"' EXIT
    curl -fsSL --proto "=${url%%:*}" --proto-redir "=${url%%:*}" --max-filesize 100000000 --max-time 540 -o "$new/archive" "$url" 2>/dev/null || die "The download failed. Nothing was installed."
    if [ -n "$mac" ]; then sum=(shasum -a 256); else sum=(sha256sum); fi
    echo "$sha256  $new/archive" | "${sum[@]}" -c --status || die "The download has the wrong SHA-256. Nothing was installed."
    mkdir "$new/program"
    if [ -n "$mac" ]; then unpack=(ditto -x -k "$new/archive" "$new/program"); else unpack=(tar -xzf "$new/archive" -C "$new/program"); fi
    "${unpack[@]}" 2>/dev/null && [ -x "$new/program/$program" ] || die "The archive holds no program. Nothing was installed."
    if [ -n "$mac" ]; then put=(perl -e 'rename($ARGV[0], $ARGV[1]) or exit 1' --); else put=(mv -T); fi
    "${put[@]}" "$new/program" "$base/$version" 2>/dev/null || { find_her >/dev/null && exit 0; die "$base/$version is in the way. Remove it and try again."; }
    [ -n "$mac" ] || "$base/$version/petrunner" launcher >/dev/null 2>&1 || true ;;
  *) die "usage: get.sh find|info|install" ;;
esac
