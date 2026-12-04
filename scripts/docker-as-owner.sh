#!/bin/sh
# Use the bind mount owner's numeric IDs, including on hosts with private 0700 directories.
set -eu
umask 077
if [ "$(id -u)" = 0 ]; then
    exec setpriv --reuid="$(stat -c %u .)" --regid="$(stat -c %g .)" --clear-groups -- "$@"
fi
exec "$@"
