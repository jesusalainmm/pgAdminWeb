#!/bin/sh
# PostgreSQL refuses a private key that isn't 0600 and owned by postgres, which a bind mount from Windows can't give...
set -eu

mkdir -p /etc/pgssl
cp /certs/server.crt /certs/server.key /certs/ca.crt /etc/pgssl/
chown postgres:postgres /etc/pgssl/*
chmod 600 /etc/pgssl/server.key

exec docker-entrypoint.sh "$@"
