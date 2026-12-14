# The machine the SSH tunnel tests go through. Throwaway accounts: it only ever listens on loopback.
FROM alpine:3
RUN apk add --no-cache openssh-server openssh-keygen \
    && ssh-keygen -A \
    && adduser -D -s /sbin/nologin tunnel && echo 'tunnel:tunnel' | chpasswd \
    && adduser -D -s /sbin/nologin noforward && echo 'noforward:noforward' | chpasswd
COPY sshd_config /etc/ssh/sshd_config
COPY entrypoint.sh /entrypoint.sh
ENTRYPOINT ["/bin/sh", "/entrypoint.sh"]
