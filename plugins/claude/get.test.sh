#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d)
server=
trap '[ -z "$server" ] || kill "$server" 2>/dev/null; rm -rf "$t"' EXIT
unset XDG_DATA_HOME http_proxy https_proxy all_proxy HTTP_PROXY HTTPS_PROXY ALL_PROXY

mac=
[ "$(uname -s)" != Darwin ] || mac=1
if [ -n "$mac" ]; then hash=(shasum -a 256) inside=Petrunner.app/Contents/MacOS/petrunner; else hash=(sha256sum) inside=petrunner; fi

mkdir -p "$(dirname "$t/pack/$inside")" "$t/www" "$t/own"
printf '#!/bin/sh\necho she\n' >"$t/pack/$inside"
head -c 200000 /dev/urandom >"$t/pack/pictures"
chmod +x "$t/pack/$inside"
cp "$t/pack/$inside" "$t/own/petrunner"
if [ -n "$mac" ]; then ditto -c -k "$t/pack" "$t/www/she"; else tar -czf "$t/www/she" -C "$t/pack" .; fi
sum=$("${hash[@]}" "$t/www/she" | cut -d' ' -f1)

cat >"$t/serve.py" <<'PY'
import http.server, sys, pathlib
body = pathlib.Path(sys.argv[1]).read_bytes()
winner = pathlib.Path(sys.argv[2])
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        print(self.path, file=sys.stderr, flush=True)
        if self.path == "/race":
            winner.parent.mkdir(parents=True)
            winner.write_text("#!/bin/sh\necho she\n")
            winner.chmod(0o755)
        if self.path == "/missing":
            return self.send_error(404)
        self.send_response(200)
        if self.path != "/short":
            self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body if self.path in ("/whole", "/race") else body[: len(body) // 2])
s = http.server.HTTPServer(("127.0.0.1", 0), H)
print(s.server_address[1], flush=True)
s.serve_forever()
PY
python3 -I "$t/serve.py" "$t/www/she" "$t/home/.local/share/petrunner/0.2.1/$inside" >"$t/port" 2>"$t/asked" &
server=$!
for _ in $(seq 100); do [ -s "$t/port" ] && break; sleep 0.1; done
url=http://127.0.0.1:$(cat "$t/port")

fail() { echo "FAIL: $1" >&2; exit 1; }
with() { sed -e "s|^nixos=.*|nixos=$t/nixos|" -e "s|^sha256=.*|sha256=$1|" -e "s|^mac_sha256=.*|mac_sha256=$1|" "$here/get.sh" >"$t/get.sh"; }
made() { with "$2"; sed -e "s|^url=.*|url=$url/$1|" -e "s|^mac_url=.*|mac_url=$url/$1|" "$t/get.sh" >"$t/get.new"; mv "$t/get.new" "$t/get.sh"; }
her() { HOME=$t/home "$BASH" "$t/get.sh" "$@"; }
nothing() { [ -z "$(find "$t/home" ! -type d 2>/dev/null)" ] && [ ! -e "$t/home/.local/share/petrunner/0.2.1" ] && ! compgen -G "$t/home/.local/share/petrunner/.new.*" >/dev/null; }
refused() {
  made "$1" "$2"
  if out=$(her install 2>&1); then fail "$3: installed"; fi
  [[ $out == *"$4"* ]] || fail "$3: said $out"
  nothing || fail "$3: left something behind"
  if her find >/dev/null; then fail "$3: found"; fi
}

with ""
if her install 2>/dev/null; then fail "empty sum: installed"; fi
if her info >/dev/null; then fail "empty sum: offered"; fi
nothing || fail "empty sum: left something"
refused whole "" "empty sum at a server" "No download is published"
[ ! -s "$t/asked" ] || fail "empty sum: asked the server"

refused whole "$(printf '0%.0s' {1..64})" "wrong sum" "wrong SHA-256"
refused cut "$sum" "cut download" "download failed"
refused short "$sum" "cut download without a length" "wrong SHA-256"
refused missing "$sum" "no such file" "download failed"

made whole "$sum"
her info | grep -q "$url/whole" || fail "info does not name the address"
[ ! -e "$t/home/.local/share/petrunner/0.2.1" ] || fail "info installed"
her install || fail "right sum: not installed"
program=$(her find)
[ "$program" = "$t/home/.local/share/petrunner/0.2.1/$inside" ] && [ "$("$program")" = she ] || fail "right sum: no program"
[ "$(ls -A "$t/home/.local/share/petrunner")" = 0.2.1 ] || fail "right sum: left something beside it"

rm -rf "$t/home"
made race "$sum"
her install 2>/dev/null || fail "another install got there first: this one says it failed"
[ "$(ls -A "$t/home/.local/share/petrunner")" = 0.2.1 ] || fail "another install got there first: left something"

rm -rf "$t/home"
mkdir -p "$t/home/.local/share/petrunner/.new.old" "$t/home/.local/share/petrunner/.new.young"
if [ -n "$mac" ]; then touch -t "$(date -v-2H +%Y%m%d%H%M)" "$t/home/.local/share/petrunner/.new.old"; else touch -d '2 hours ago' "$t/home/.local/share/petrunner/.new.old"; fi
made whole "$sum"
her install || fail "beside a leftover: not installed"
[ ! -e "$t/home/.local/share/petrunner/.new.old" ] || fail "an old leftover stays"
[ -e "$t/home/.local/share/petrunner/.new.young" ] || fail "an install under way was removed"

rm -rf "$t/home"
(cd "$t" && XDG_DATA_HOME=elsewhere her install) || fail "relative XDG_DATA_HOME: not installed"
[ "$(cd "$t" && XDG_DATA_HOME=elsewhere her find)" = "$t/home/.local/share/petrunner/0.2.1/$inside" ] || fail "relative XDG_DATA_HOME was used"

rm -rf "$t/home"
mkdir "$t/bin"
printf '#!/bin/sh\necho "$*" >%s/curled\nexit 1\n' "$t" >"$t/bin/curl"
chmod +x "$t/bin/curl"
with "$sum"
if PATH=$t/bin:$PATH her install 2>/dev/null; then fail "stand-in curl: installed"; fi
[[ $(cat "$t/curled") == *"--proto =https --proto-redir =https --max-filesize "* ]] || fail "curl may leave https or fill the disk: $(cat "$t/curled")"

rm -rf "$t/home"
mkdir -p "$t/home/.local/share/petrunner/local"
ln -s "$t/own/petrunner" "$t/home/.local/share/petrunner/local/petrunner"
sed "s|^nixos=.*|nixos=$t/nixos|" "$here/get.sh" >"$t/get.sh"
[ "$(her find)" = "$t/home/.local/share/petrunner/local/petrunner" ] || fail "own build: not found"
: >"$t/asked"
made whole "$sum"
her install || fail "own build: install complains"
[ ! -s "$t/asked" ] || fail "own build: downloaded all the same"
rm -rf "$t/home"
touch "$t/nixos"
: >"$t/asked"
refused whole "$sum" "NixOS" "On NixOS"
if out=$(her info); then fail "NixOS: offered"; fi
[[ $out == "On NixOS"* ]] || fail "NixOS: info said $out"
[ ! -s "$t/asked" ] || fail "NixOS: asked the server"
mkdir -p "$t/home/.local/share/petrunner/local"
ln -s "$t/own/petrunner" "$t/home/.local/share/petrunner/local/petrunner"
[ "$(her find)" = "$t/home/.local/share/petrunner/local/petrunner" ] && her install || fail "NixOS: own build not taken"
echo "get.sh: ok"
