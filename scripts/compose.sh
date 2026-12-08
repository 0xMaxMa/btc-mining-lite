#!/bin/sh
set -eu

STATE_DIR=${STATE_DIR:-./datadir}
config_file=$STATE_DIR/miner.json
if [ "${1:-}" = up ]; then sh "$(dirname "$0")/node-guard.sh" docker "$STATE_DIR"; fi
nvidia_passthrough=true
case "$(uname -s)" in
    Darwin)
        # Only label hardware from this Mac when Compose uses local Docker Desktop.
        endpoint=${DOCKER_HOST:-}
        if [ -z "$endpoint" ] || [ -n "${DOCKER_CONTEXT:-}" ]; then
            endpoint=$(docker context inspect --format '{{.Endpoints.docker.Host}}' 2>/dev/null) || endpoint=
        fi
        case "$endpoint" in
            unix://*)
                nvidia_passthrough=false
                if [ "$(docker info --format '{{.OperatingSystem}}' 2>/dev/null)" = "Docker Desktop" ]; then
                    BTC_MAC_HOST_GPU=$(sh "$(dirname "$0")/../src/gpu/mac-inventory.sh") || BTC_MAC_HOST_GPU=
                    export BTC_MAC_HOST_GPU
                fi
                ;;
        esac
        ;;
    CYGWIN*|MSYS*|MINGW*)
        # Windows Compose needs a drive path for the host side of bind mounts.
        STATE_DIR=$(cygpath -am -- "$STATE_DIR")
        export STATE_DIR
        ;;
esac
if [ "${1:-}" = up ] && [ "$nvidia_passthrough" = true ]; then
    requested=${GPU:-}
    if [ -z "$requested" ]; then
        # miner.json is a flat object of booleans and numbers. Match the whole
        # field so GPU_PERCENT and GPU_BATCH_SIZE cannot enable a device.
        requested=$(awk 'BEGIN { RS = "," }
            {
                sub(/^[[:space:]]*{/, "")
                sub(/}[[:space:]]*$/, "")
                if ($0 ~ /^[[:space:]]*"GPU"[[:space:]]*:[[:space:]]*true[[:space:]]*$/) enabled = 1
            }
            END { print enabled ? "true" : "false" }
        ' < "$config_file")
    fi
    case "$requested" in
        true) set -- -f docker-compose.yml -f docker-compose.gpu.yml "$@" ;;
        false) ;;
        *) echo 'GPU must be true or false' >&2; exit 2 ;;
    esac
fi
exec docker compose "$@"
