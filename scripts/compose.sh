#!/bin/sh
set -eu

# Windows Docker Compose needs a drive path for the host side of bind mounts.
case "$(uname -s)" in
    Darwin)
        # Only label hardware from this Mac when Compose uses local Docker Desktop.
        endpoint=${DOCKER_HOST:-}
        if [ -z "$endpoint" ] || [ -n "${DOCKER_CONTEXT:-}" ]; then
            endpoint=$(docker context inspect --format '{{.Endpoints.docker.Host}}' 2>/dev/null) || endpoint=
        fi
        case "$endpoint" in
            unix://*)
                if [ "$(docker info --format '{{.OperatingSystem}}' 2>/dev/null)" = "Docker Desktop" ]; then
                    BTC_MAC_HOST_GPU=$(sh "$(dirname "$0")/../src/gpu/mac-inventory.sh") || BTC_MAC_HOST_GPU=
                    export BTC_MAC_HOST_GPU
                fi
                ;;
        esac
        ;;
    CYGWIN*|MSYS*|MINGW*)
        STATE_DIR=$(cygpath -am -- "$STATE_DIR")
        export STATE_DIR
        ;;
esac
exec docker compose "$@"
