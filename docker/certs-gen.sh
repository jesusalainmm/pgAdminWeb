#!/bin/sh
# Test CA, a server certificate for localhost/127.0.0.1 (pgssl behind the bastion) and a client certificate for the role `certuser`.
set -eu
cd /certs

# Certificates from before the bastion lack its name for this server, so they are made again.
[ -f ca.crt ] && openssl x509 -in server.crt -noout -text | grep -q 'DNS:pgssl' && exit 0

openssl req -new -x509 -days 3650 -nodes -newkey rsa:2048 -subj "/CN=PostgreAdmin Test CA" -keyout ca.key -out ca.crt

openssl req -new -nodes -newkey rsa:2048 -subj "/CN=localhost" -keyout server.key -out server.csr
printf 'subjectAltName=DNS:localhost,DNS:pgssl,IP:127.0.0.1\n' > server.ext
openssl x509 -req -in server.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 3650 -extfile server.ext -out server.crt

openssl req -new -nodes -newkey rsa:2048 -subj "/CN=certuser" -keyout client.key -out client.csr
openssl x509 -req -in client.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 3650 -out client.crt

rm -f server.csr server.ext client.csr ca.srl

# openssl writes keys as 0600 root, and the tests read this one from the host as an ordinary user (Linux, CI).
chmod 644 client.key
