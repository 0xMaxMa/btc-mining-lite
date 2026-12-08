#!/bin/sh
# Start a dedicated pruned node and reuse its wallet and miner on later runs.
set -eu
umask 077
mkdir -p "$STATE_DIR"
miner="$PWD/target/release/btc-mining-lite"
node="$STATE_DIR/node"
session=btc-mining-lite

core_bin() {
    if command -v bitcoind >/dev/null && command -v bitcoin-cli >/dev/null; then
        dirname "$(command -v bitcoind)"
        return
    fi
    version=32.1
    core="$STATE_DIR/bitcoin-$version"
    if [ ! -x "$core/bin/bitcoind" ]; then
        case "$(uname -s)-$(uname -m)" in
            Darwin-arm64) platform=arm64-apple-darwin; sha=cd3dcdacb4ff861e862b2d7df4786ecef66472e2468dca1673a70dd761e064e7 ;;
            Darwin-x86_64) platform=x86_64-apple-darwin; sha=53b1e6ffd92843ca82ef4a737d7a53cb0a9fab15816a417a41f12fc954071447 ;;
            Linux-aarch64) platform=aarch64-linux-gnu; sha=7ed37c7373eb6aa3e3f72842596a1afeba1b223717033cade9842b25773e1922 ;;
            Linux-x86_64) platform=x86_64-linux-gnu; sha=61545c17c3120fb7412f896d248b11993af04ec8817aad3649c55b2afb044963 ;;
            *) echo 'Install Bitcoin Core for this platform first.' >&2; return 1 ;;
        esac
        stage=$(mktemp -d "$STATE_DIR/.core.XXXXXX")
        (
            trap 'rm -rf "$stage"' EXIT
            cd "$stage"
            curl -fSL --retry 3 "https://bitcoincore.org/bin/bitcoin-core-$version/bitcoin-$version-$platform.tar.gz" -o core.tar.gz || exit 1
            if command -v sha256sum >/dev/null; then
                printf '%s  core.tar.gz\n' "$sha" | sha256sum -c - >&2 || exit 1
            else
                printf '%s  core.tar.gz\n' "$sha" | shasum -a 256 -c - >&2 || exit 1
            fi
            tar -xzf core.tar.gz "bitcoin-$version/bin/bitcoind" "bitcoin-$version/bin/bitcoin-cli" "bitcoin-$version/libexec/bitcoin-node" || exit 1
            mv "bitcoin-$version" "$core"
        ) || return 1
    fi
    printf '%s\n' "$core/bin"
}

[ "$NETWORK" = mainnet ] || { echo 'make solo runs mainnet. For regtest use make run NETWORK=regtest.' >&2; exit 1; }
bin=$(core_bin)
mkdir -p "$node"
sh "$(dirname "$0")/node-guard.sh" native "$STATE_DIR"
if ! "$bin/bitcoin-cli" -datadir="$node" getblockcount >/dev/null 2>&1; then
    nice -n 12 "$bin/bitcoind" -datadir="$node" -daemonwait -prune=2048 -dbcache=256 -par=1 -listen=0 -disablewallet=1 -maxconnections=12
fi
address=${BTC_ADDRESS:-}
if [ -z "$address" ]; then
    if [ ! -e "$WALLET_FILE" ]; then
        "$miner" create-wallet --network mainnet --output "$WALLET_FILE"
    fi
    address=$(awk -F= '$1 == "address" {print $2; exit}' "$WALLET_FILE")
fi
set -- "$miner" --config "$STATE_DIR/miner.json" --network mainnet --address "$address" --cookie "$node/.cookie" --log-file "$LOG_FILE"
if [ -n "${CORES:-}" ]; then set -- "$@" --cores "$CORES"; fi
if [ -n "${CPU_PERCENT:-}" ]; then set -- "$@" --cpu-percent "$CPU_PERCENT"; fi
if [ -n "${GPU:-}" ]; then set -- "$@" "--gpu=$GPU"; fi
batch_size=${GPU_BATCH_SIZE:-${GPU_THREADS:-}}
if [ -n "$batch_size" ]; then set -- "$@" --gpu-batch-size "$batch_size"; fi
if [ -n "${GPU_PERCENT:-}" ]; then set -- "$@" --gpu-percent "$GPU_PERCENT"; fi
if command -v tmux >/dev/null; then
    if ! tmux has-session -t "=$session" 2>/dev/null; then
        tmux new-session -d -s "$session" -n miner -c "$PWD" "$@"
    fi
    printf 'Dashboard: tmux attach -t %s\n' "$session"
    if [ -t 0 ] && [ -t 1 ]; then
        if [ -n "${TMUX:-}" ]; then exec tmux switch-client -t "=$session"; fi
        exec tmux attach -t "=$session"
    fi
else
    # The foreground dashboard also works on systems without tmux.
    exec "$@"
fi
