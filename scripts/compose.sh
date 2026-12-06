#!/bin/sh
set -eu

# Windows Docker Compose needs a drive path for the host side of bind mounts.
case "$(uname -s)" in
    CYGWIN*|MSYS*|MINGW*)
        STATE_DIR=$(cygpath -am -- "$STATE_DIR")
        export STATE_DIR
        ;;
esac
exec docker compose "$@"
