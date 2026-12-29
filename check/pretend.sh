#!/usr/bin/env bash
set -euo pipefail
program=${1:-petrunner}
step=${2:-4}

coproc her { "$program" link pretend; }
into=${her[1]}
line() { printf '%s\n' "$1" >&"$into"; }
state() { line "{\"t\":\"state\",\"s\":\"a1\",\"e\":\"$1\"}"; sleep "$step"; }
wanted=
listen() {
  local said
  while read -r -t 0.1 said <&"${her[0]}"; do
    case $said in *'"want"'*'"text":true'*) wanted=1 ;; *'"want"'*) wanted= ;; esac
  done
}

line '{"t":"open","s":"a1","name":"my-project"}'
line '{"t":"typed","s":"a1"}'
for e in think write run wait run; do state "$e"; done
if [ -n "${ANSWER:-}" ]; then
  listen
  if [ -n "$wanted" ]; then
    words=${ANSWER//\\/\\\\}
    line "{\"t\":\"text\",\"s\":\"a1\",\"text\":\"${words//\"/\\\"}\"}"
  else
    echo "pretend: she asks for no answer now. Is her voice on? (petrunner voice on)" >&2
  fi
fi
state done
line '{"t":"typed","s":"a1"}'
for e in think failed idle; do state "$e"; done
line '{"t":"close","s":"a1"}'
exec {into}>&-
wait "$her_PID"
