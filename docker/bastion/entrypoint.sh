#!/bin/sh
# Writes the keys the tests log in with (once, into the mounted docker/ssh folder) and starts sshd.
set -eu
cd /keys

[ -f client_ed25519 ] || ssh-keygen -q -t ed25519 -N '' -C pgweb-test -f client_ed25519
[ -f client_rsa ] || ssh-keygen -q -t rsa -b 3072 -N '' -C pgweb-test -f client_rsa
[ -f client_locked ] || ssh-keygen -q -t ed25519 -N 'tunnel phrase' -C pgweb-test -f client_locked

# The tests read these from the host as an ordinary user (Linux, CI). They open nothing but this container.
chmod 644 client_ed25519 client_rsa client_locked

mkdir -p /etc/ssh/authorized_keys
cat client_ed25519.pub client_rsa.pub client_locked.pub > /etc/ssh/authorized_keys/tunnel
chmod 644 /etc/ssh/authorized_keys/tunnel

exec /usr/sbin/sshd -D -e
