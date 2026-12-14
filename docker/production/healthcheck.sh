#!/bin/sh
# In production the app answers only to the host of APP_URL, so the check has to ask for it by that name.
set -eu

url=${APP_URL:-http://localhost}
host=${url#*://}

exec curl --fail --silent --show-error --output /dev/null \
    --header "Host: ${host%%/*}" "http://127.0.0.1:${SERVER_PORT:-8000}/up"
