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
        true)
            # Docker refuses to start a container that reserves a GPU it cannot provide, for example on a PC
            # without an NVIDIA card or WSL driver. Try a throwaway miner first and fall back to CPU mining.
            docker compose build miner
            if probe=$(docker compose -f docker-compose.yml -f docker-compose.gpu.yml \
                run --rm --no-deps -T --entrypoint true miner 2>&1); then
                set -- -f docker-compose.yml -f docker-compose.gpu.yml "$@"
            elif printf '%s\n' "$probe" | grep -qi -E 'nvidia|gpu'; then
                reason=$(printf '%s\n' "$probe" | grep -i -E 'nvidia|gpu' | tail -n 1)
                echo "GPU is on, but Docker cannot give the miner an NVIDIA GPU: $reason" >&2
                echo 'Starting the miner on CPU only. For GPU mining install the NVIDIA driver with WSL support (Windows)' >&2
                echo 'or the NVIDIA Container Toolkit (Linux), then run make docker-up again. Set "GPU": false to skip this check.' >&2
            else
                printf '%s\n' "$probe" >&2
                exit 1
            fi
            ;;
        false) ;;
        *) echo 'GPU must be true or false' >&2; exit 2 ;;
    esac
fi
exec docker compose "$@"
