#!/bin/sh
# Stop what make solo started: the miner in tmux, then Bitcoin Core. Wait until Core has finished writing its
# databases, so the data directory is safe to move, copy or use from Docker afterwards.
set -eu
node="$STATE_DIR/node"
session=btc-mining-lite

if command -v tmux >/dev/null && tmux has-session -t "=$session" 2>/dev/null; then
    tmux send-keys -t "=$session:" C-c
    i=0
    while tmux has-session -t "=$session" 2>/dev/null; do
        i=$((i + 1))
        if [ "$i" -gt 20 ]; then
            tmux kill-session -t "=$session"
            break
        fi
        sleep 0.5
    done
    echo 'Miner stopped.'
else
    echo 'No miner running in tmux.'
fi

cli=$(command -v bitcoin-cli || ls "$STATE_DIR"/bitcoin-*/bin/bitcoin-cli 2>/dev/null | tail -n 1 || true)
if [ -z "$cli" ]; then
    echo 'bitcoin-cli not found, so Bitcoin Core was not started by make solo.'
    exit 0
fi
pid=$(cat "$node/bitcoind.pid" 2>/dev/null || true)
if ! "$cli" -datadir="$node" stop >/dev/null 2>&1; then
    echo "Bitcoin Core is not running on $node."
    exit 0
fi
printf 'Stopping Bitcoin Core'
i=0
while [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; do
    i=$((i + 1))
    if [ "$i" -gt 600 ]; then
        echo
        echo "Bitcoin Core (PID $pid) is still shutting down after 10 minutes. Wait for it before moving the data." >&2
        exit 1
    fi
    [ $((i % 5)) -ne 0 ] || printf '.'
    sleep 1
done
echo
echo 'Bitcoin Core stopped.'
