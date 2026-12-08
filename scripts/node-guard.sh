#!/bin/sh
# Refuse to start Bitcoin Core in one mode while the other mode already uses the same data directory.
# Core's own .lock does not reach across Docker Desktop's file sharing: a node on the Mac and a node in
# Docker's Linux VM can both lock STATE_DIR/node, write the same databases at once and corrupt them.
# usage: sh scripts/node-guard.sh docker|native STATE_DIR
#   docker: before starting the Compose node, look for a bitcoind on this machine using STATE_DIR/node
#   native: before starting a local bitcoind, look for any container (running or not) that mounts STATE_DIR/node
set -u
mode=$1
node=$(cd "$2/node" 2>/dev/null && pwd -P) || exit 0   # no data directory yet: nothing to protect
same_dir() { [ "$(cd "$1" 2>/dev/null && pwd -P)" = "$node" ]; }
warning="Two nodes on one data directory corrupt it, and Bitcoin Core's lock does not work across Docker Desktop."

case "$(uname -s)" in
    CYGWIN*|MSYS*|MINGW*)
        # Cygwin's ps cannot see a native bitcoind.exe, and Docker Desktop reports mount paths in its own
        # form, so ask Windows for the processes and Compose for this project's node container.
        winnode=$(cygpath -am -- "$node")
        case "$mode" in
            docker)
                helper=$(cygpath -aw -- "$(dirname "$0")/windows-node.ps1")
                if ! pids=$(powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$helper" \
                    -Action find -DataDir "$winnode"); then
                    echo "Could not check whether a Windows bitcoind uses $winnode. Run make stop first." >&2
                    exit 1
                fi
                pids=$(printf '%s' "$pids" | tr -d '\r' | tr '\n' ' ')
                if [ -n "${pids% }" ]; then
                    echo "bitcoind (PID ${pids% }) on this PC already uses $winnode. Run make stop first." >&2
                    echo "$warning" >&2
                    exit 1
                fi
                ;;
            native)
                command -v docker >/dev/null 2>&1 || exit 0
                ids=$(docker compose ps -aq node 2>/dev/null) || exit 0   # Docker not running
                if [ -n "$ids" ]; then
                    echo "The Compose node container of this project exists and uses $winnode." >&2
                    echo "Run make docker-down first, so Docker cannot start that node again while this one runs." >&2
                    echo "$warning" >&2
                    exit 1
                fi
                ;;
        esac
        exit 0
        ;;
esac

case "$mode" in
    docker)
        ps -axo pid=,comm= 2>/dev/null | awk '$0 ~ /(^|\/)bitcoind$/ {print $1}' | while read -r pid; do
            dir=$(ps -o args= -p "$pid" | tr ' ' '\n' | sed -n 's/^--*datadir=//p' | head -n 1)
            if [ -n "$dir" ] && same_dir "$dir"; then
                echo "bitcoind (PID $pid) on this machine already uses $node." >&2
                echo "Stop it first with make stop." >&2
                echo "$warning" >&2
                exit 1
            fi
        done || exit 1
        ;;
    native)
        command -v docker >/dev/null 2>&1 || exit 0
        ids=$(docker ps -aq 2>/dev/null) || exit 0   # Docker not running
        [ -n "$ids" ] || exit 0
        tab=$(printf '\t')
        # shellcheck disable=SC2086
        docker inspect --format '{{range .Mounts}}{{$.Name}}{{"\t"}}{{$.State.Status}}{{"\t"}}{{.Source}}{{"\n"}}{{end}}' $ids 2>/dev/null |
            while IFS=$tab read -r name status src; do
                if [ -n "$src" ] && { [ "$src" = "$node" ] || same_dir "$src"; }; then
                    echo "Container ${name#/} ($status) already uses $node." >&2
                    echo "Run make docker-down first, so Docker cannot start that node again while this one runs." >&2
                    echo "$warning" >&2
                    exit 1
                fi
            done || exit 1
        ;;
    *) echo 'usage: node-guard.sh docker|native STATE_DIR' >&2; exit 2 ;;
esac
