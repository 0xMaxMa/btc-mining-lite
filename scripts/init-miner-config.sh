#!/bin/sh
# Publish the complete defaults only if the user has no config yet.
set -eu
umask 077
dir=$1
file=$dir/miner.json
[ ! -f "$file" ] || exit 0
mkdir -p "$dir"
tmp=$(mktemp "$dir/.miner-config.XXXXXX")
trap 'rm -f "$tmp"' EXIT
cat > "$tmp" <<'JSON'
{
  "CORES": 1,
  "CPU_PERCENT": 25,
  "GPU": false,
  "GPU_BATCH_SIZE": 4096,
  "GPU_PERCENT": 10
}
JSON
ln "$tmp" "$file" || [ -f "$file" ]
