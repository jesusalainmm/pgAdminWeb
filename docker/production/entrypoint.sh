#!/bin/sh
# With no arguments: bring the app's own database up to date and serve. With them, run that command of the app,
# such as `key:generate --show`.
set -eu

if [ "$#" -gt 0 ]; then
    exec pgadminweb "$@"
fi

if [ -z "${APP_KEY:-}" ]; then
    echo 'Falta APP_KEY. Genera una con: docker run --rm pgadminweb key:generate --show' >&2
    exit 1
fi

pgadminweb migrate --force
exec pgadminweb
