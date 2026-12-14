# PostgreAdmin for production: the binary, its assets and views, and the PostgreSQL 19 client programs that full
# dumps need. Build from the repository root (docker/production/compose.yml does):
#
#   docker build -t pgadminweb .

FROM node:24-trixie-slim AS assets
WORKDIR /build
COPY package.json package-lock.json ./
RUN npm ci
COPY vite.config.ts tsconfig.json ./
COPY resources resources
COPY public/favicon.ico public/
RUN npm run build

FROM rust:1.100-slim-trixie AS binary
WORKDIR /build
COPY Cargo.toml Cargo.lock build.rs ./
COPY .cargo/config.toml .cargo/
COPY crates crates
COPY database database
COPY src src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --release --locked && cp target/release/pgadminweb /pgadminweb

FROM debian:trixie-slim
# pg_dump must be at least as new as the server it dumps, so the newest one comes from PostgreSQL's own repository.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl postgresql-common \
    && /usr/share/postgresql-common/pgdg/apt.postgresql.org.sh -y \
    && apt-get install -y --no-install-recommends postgresql-client-19 \
    && apt-get dist-clean \
    && useradd --system --uid 10001 --home-dir /app --shell /usr/sbin/nologin pgweb

WORKDIR /app
COPY --from=binary /pgadminweb /usr/local/bin/pgadminweb
COPY --from=assets /build/public public
COPY resources/views resources/views
COPY --chmod=755 docker/production/entrypoint.sh docker/production/healthcheck.sh /usr/local/bin/
RUN install -d -o pgweb -g pgweb storage storage/app storage/logs

ENV APP_NAME=PostgreAdmin \
    APP_ENV=production \
    APP_DEBUG=false \
    LOG_CHANNEL=stderr \
    LOG_LEVEL=info \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000 \
    DB_CONNECTION=sqlite \
    DATABASE_URL="sqlite://storage/app/database.sqlite?mode=rwc&journal_mode=wal&busy_timeout=5000" \
    SESSION_DRIVER=database \
    CACHE_STORE=database \
    QUEUE_CONNECTION=database \
    PGWEB_PG_DUMP=/usr/lib/postgresql/19/bin

USER pgweb
VOLUME /app/storage
EXPOSE 8000
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s CMD ["healthcheck.sh"]
ENTRYPOINT ["entrypoint.sh"]
