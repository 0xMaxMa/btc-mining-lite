#!/bin/sh
# The miner has a separate PID namespace. Publish Core's resident anonymous memory after a successful RPC check.
set -eu
"$@" >/dev/null
tmp=$(mktemp .miner-anon.XXXXXX) || exit 0
trap 'rm -f "$tmp"' EXIT
if awk '/^RssAnon:/ && $2 ~ /^[0-9]+$/ && $3 == "kB" {print $2; found=1} END {exit !found}' /proc/1/status >"$tmp"; then
    mv -f "$tmp" .miner-anon-kib || :
fi
