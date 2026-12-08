#!/bin/sh
# Stop what make solo started: the miner, then Bitcoin Core. Wait until Core has finished writing its
# databases, so the data directory is safe to move, copy or use from Docker afterwards.
set -eu
windows=false
exe=
case "$(uname -s)" in
    CYGWIN*|MSYS*|MINGW*)
        windows=true
        exe=.exe
        STATE_DIR=$(cygpath -am -- "$STATE_DIR")
        helper=$(cygpath -aw -- "$(dirname "$0")/windows-node.ps1")
        ;;
esac
win_helper() {
    powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$helper" "$@"
}
node="$STATE_DIR/node"
session=btc-mining-lite

if [ "$windows" = true ]; then
    # The Windows miner runs in the foreground of another window; end it there.
    stopped=$(win_helper -Action stop-miner -StateDir "$STATE_DIR" | tr -d '\r')
    case "$stopped" in ''|*[!0-9]*) stopped=0 ;; esac
    if [ "$stopped" -gt 0 ]; then echo 'Miner stopped.'; else echo 'No miner running.'; fi
elif command -v tmux >/dev/null && tmux has-session -t "=$session" 2>/dev/null; then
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

cli=$(command -v bitcoin-cli || ls "$STATE_DIR"/bitcoin-*/bin/bitcoin-cli"$exe" 2>/dev/null | tail -n 1 || true)
if [ -z "$cli" ]; then
    echo 'bitcoin-cli not found, so Bitcoin Core was not started by make solo.'
    exit 0
fi
pid=$(cat "$node/bitcoind.pid" 2>/dev/null | tr -d '\r' || true)
if ! "$cli" -datadir="$node" stop >/dev/null 2>&1; then
    echo "Bitcoin Core is not running on $node."
    exit 0
fi
printf 'Stopping Bitcoin Core'
if [ "$windows" = true ]; then
    # kill -0 cannot see Windows process IDs, so let Windows wait for the process.
    if [ -n "$pid" ] && ! win_helper -Action wait -Id "$pid"; then
        echo
        exit 1
    fi
else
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
fi
echo
echo 'Bitcoin Core stopped.'
