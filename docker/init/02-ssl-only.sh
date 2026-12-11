#!/bin/sh
# Only on the `pgssl` server: certuser needs a client certificate and plain TCP is rejected.
# Written as an `if` instead of `exit`, because the image sources scripts that aren't executable...
if [ "${PGSSL_ONLY:-}" = "1" ]; then
    sed -i '1i hostssl all certuser all cert\nhostnossl all all all reject' "$PGDATA/pg_hba.conf"
fi
