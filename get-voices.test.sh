#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d)
server=
trap '[ -z "$server" ] || kill "$server" 2>/dev/null; rm -rf "$t"' EXIT
unset XDG_DATA_HOME http_proxy https_proxy all_proxy HTTP_PROXY HTTPS_PROXY ALL_PROXY

ears=sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8
light=sherpa-onnx-supertonic-3-tts-int8-2026-05-11
mkdir -p "$t/pack/$ears" "$t/pack/$light" "$t/pack/voice4" "$t/www"
head -c 100000 /dev/urandom >"$t/pack/$ears/tokens.txt"
head -c 100000 /dev/urandom >"$t/pack/$light/voice.bin"
head -c 100000 /dev/urandom >"$t/pack/voice4/libnr-voice4.so"
tar -cjf "$t/www/ears" -C "$t/pack" "$ears"
tar -cjf "$t/www/light" -C "$t/pack" "$light"
tar -czf "$t/www/voice4" -C "$t/pack/voice4" .
mac=
[ "$(uname -s)" != Darwin ] || mac=1
if [ -n "$mac" ]; then hash=(shasum -a 256); else hash=(sha256sum); fi
sum() { "${hash[@]}" "$t/www/$1" | cut -d' ' -f1; }
ears_sum=$(sum ears) light_sum=$(sum light) voice4_sum=$(sum voice4) zeros=$(printf '0%.0s' {1..64})

cat >"$t/serve.py" <<'PY'
import http.server, sys, pathlib, time
www = pathlib.Path(sys.argv[1])
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        print(self.path, file=sys.stderr, flush=True)
        _, how, name = self.path.split("/")
        body = (www / name).read_bytes()
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body if how == "whole" else body[: len(body) // 2])
        if how == "stall":
            self.wfile.flush()
            time.sleep(60)
s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
s.daemon_threads = True
print(s.server_address[1], flush=True)
s.serve_forever()
PY
python3 -I "$t/serve.py" "$t/www" >"$t/port" 2>"$t/asked" &
server=$!
for _ in $(seq 100); do [ -s "$t/port" ] && break; sleep 0.1; done
url=http://127.0.0.1:$(cat "$t/port")

fail() { echo "FAIL: $1" >&2; exit 1; }
made() {
  sed -e "s|^ears_url=.*|ears_url=$url/$1/ears|" -e "s|^ears_sha=.*|ears_sha=$2|" \
    -e "s|^light_url=.*|light_url=$url/whole/light|" -e "s|^light_sha=.*|light_sha=$light_sum|" \
    -e "s|^voice4_url=.*|voice4_url=$url/whole/voice4|" -e "s|^voice4_sha=.*|voice4_sha=$3|" "$here/get-voices.sh" >"$t/get.sh"
}
get() { HOME=$t/home "$BASH" "$t/get.sh" "$@" </dev/null 2>&1; }
base=$t/home/.local/share/netrunner
files() { find "$t/home" ! -type d 2>/dev/null | sort; }
leftovers() { find "$t/home" -name '.new.*' 2>/dev/null; }
refused() {
  if out=$(get "${@:2}"); then fail "$1: said it worked: $out"; fi
  [[ $out == *"$1"* ]] || fail "$1: said $out"
  [ -z "$(files)$(leftovers)" ] || fail "$1: left something: $(files) $(leftovers)"
}

made whole "$ears_sum" "$voice4_sum"
refused "Nothing was loaded" voice4
[[ $out == *"Parakeet"*"CC BY 4.0"*"OpenRAIL-M"*"rules of use"* ]] || fail "what it loads is not said: $out"
if [ -n "$mac" ]; then
  [[ $out == *"Voice 4 is for Linux only."* ]] && [[ $out != *Vulkan* ]] || fail "Voice 4 is offered on a Mac: $out"
else
  [[ $out == *"CC BY-NC-SA 4.0"*"Please do not use her voice to deceive anyone."*"Vulkan"* ]] || fail "what Voice 4 is is not said: $out"
fi
if out=$(echo y | HOME=$t/home "$BASH" "$t/get.sh" 2>&1); then fail "a pipe was taken for a yes"; fi
[ ! -s "$t/asked" ] || fail "asked the server without a yes"

made whole "$zeros" "$voice4_sum"
refused "wrong SHA-256" --yes
made cut "$ears_sum" "$voice4_sum"
refused "download of Parakeet failed" --yes

mkdir "$t/bin"
printf '%s\n' '#!/bin/sh' 'echo h' 'echo "x 1 1 1000 1% /"' >"$t/bin/df"
chmod +x "$t/bin/df"
made whole "$ears_sum" "$voice4_sum"
: >"$t/asked"
PATH=$t/bin:$PATH refused "Not enough disk space" --yes
[ ! -s "$t/asked" ] || fail "too little disk space: asked the server"

for sig in INT TERM; do
  made stall "$ears_sum" "$voice4_sum"
  HOME=$t/home python3 -I - "$t/get.sh" "$sig" "$base/speech" "$BASH" <<'PY' || fail "$sig: did not end"
import os, signal, subprocess, sys, time, glob
p = subprocess.Popen([sys.argv[4], sys.argv[1], "--yes"], start_new_session=True, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
for _ in range(100):
    if glob.glob(sys.argv[3] + "/.new.*/archive"):
        break
    time.sleep(0.1)
else:
    sys.exit("no download seen")
os.killpg(p.pid, getattr(signal, "SIG" + sys.argv[2]))
sys.exit(0 if p.wait(10) != 0 else "ended well")
PY
  [ -z "$(files)$(leftovers)" ] || fail "$sig: left something: $(files) $(leftovers)"
done

rm -rf "$t/home"
made whole "$ears_sum" ""
: >"$t/asked"
out=$(get voice4 --yes) || fail "empty sum: $out"
if [ -n "$mac" ]; then why="Voice 4 is for Linux only."; else why="not published yet"; fi
[[ $out == *"$why"* ]] || fail "empty sum: said $out"
[ -f "$base/speech/$ears/tokens.txt" ] && [ -f "$base/speech/$light/voice.bin" ] && [ ! -e "$base/voice4" ] || fail "empty sum: $(files)"
! grep -q voice4 "$t/asked" || fail "empty sum: asked for Voice 4"
[ -z "$(leftovers)" ] || fail "empty sum: left $(leftovers)"

rm -rf "$t/home"
mkdir -p "$base/speech/$ears" "$base/voice4"
echo mine >"$base/speech/$ears/mine"
ln -s nowhere "$base/speech/$light"
made whole "$ears_sum" "$voice4_sum"
: >"$t/asked"
out=$(get voice4 --yes) || fail "existing folders: $out"
[ "$(files)" = "$(printf '%s\n' "$base/speech/$ears/mine" "$base/speech/$light")" ] && [ "$(cat "$base/speech/$ears/mine")" = mine ] &&
  [ "$(readlink "$base/speech/$light")" = nowhere ] && [ -z "$(ls -A "$base/voice4")" ] || fail "existing folders were changed: $(files)"
[ ! -s "$t/asked" ] || fail "existing folders: asked the server"

rm -rf "$t/home"
made whole "$ears_sum" "$voice4_sum"
out=$(XDG_DATA_HOME=$t/home/elsewhere get voice4 --yes) || fail "right sum: $out"
other=$t/home/elsewhere/netrunner
{ if [ -n "$mac" ]; then [ ! -e "$other/voice4" ]; else cmp "$other/voice4/libnr-voice4.so" "$t/pack/voice4/libnr-voice4.so"; fi; } && cmp "$other/speech/$ears/tokens.txt" "$t/pack/$ears/tokens.txt" &&
  [ -f "$other/speech/$light/voice.bin" ] && [ -z "$(leftovers)" ] || fail "right sum: $(files)"
(cd "$t" && XDG_DATA_HOME=relative get --yes >/dev/null) && [ -d "$base/speech/$ears" ] && [ ! -e "$t/relative" ] || fail "relative XDG_DATA_HOME was used"

rm -rf "$t/home" "$t/bin/df"
printf '#!/bin/sh\necho "$*" >%s/curled\nexit 1\n' "$t" >"$t/bin/curl"
chmod +x "$t/bin/curl"
sed -e 's|^voice4_sha=.*|voice4_sha=1|' "$here/get-voices.sh" >"$t/get.sh"
if PATH=$t/bin:$PATH get --yes >/dev/null; then fail "stand-in curl: installed"; fi
[[ $(cat "$t/curled") == *"--proto =https --proto-redir =https "*"--max-filesize "*"https://github.com/"* ]] || fail "curl may leave https: $(cat "$t/curled")"
echo "get-voices.sh: ok"
