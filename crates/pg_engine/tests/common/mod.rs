#![allow(dead_code)]

use std::path::Path;

use pg_engine::ConnectionParams;

pub struct TestServer {
    pub label: String,
    pub params: ConnectionParams,
}

/// The servers to test against: the one in `PGWEB_TEST_PG_URL` (what CI sets), or else the three
/// from `docker compose -f docker/compose.yml up -d --wait`.
pub fn servers() -> Vec<TestServer> {
    if let Ok(url) = std::env::var("PGWEB_TEST_PG_URL") {
        return vec![from_url(&url)];
    }

    [(17, 5417), (18, 5418), (19, 5419)]
        .into_iter()
        .map(|(major, port)| TestServer {
            label: format!("pg{major}"),
            params: ConnectionParams::new("127.0.0.1", port, "postgres", "postgres"),
        })
        .collect()
}

/// The PostgreSQL 19 that only accepts TLS, with certificates in `docker/certs`.
pub fn ssl_params() -> ConnectionParams {
    ConnectionParams::new("127.0.0.1", 5420, "postgres", "postgres")
}

pub fn certs(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docker/certs")
        .join(file);

    std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "{}: {error}; start it with docker compose -f docker/compose.yml up -d --wait pgssl",
            path.display()
        )
    })
}

fn from_url(url: &str) -> TestServer {
    let config: tokio_postgres::Config = url.parse().expect("PGWEB_TEST_PG_URL isn't a valid connection string");

    let host = match config.get_hosts().first() {
        Some(tokio_postgres::config::Host::Tcp(host)) => host.clone(),
        _ => panic!("PGWEB_TEST_PG_URL needs a TCP host"),
    };

    let mut params = ConnectionParams::new(
        host,
        config.get_ports().first().copied().unwrap_or(5432),
        config.get_user().unwrap_or("postgres"),
        String::from_utf8_lossy(config.get_password().unwrap_or_default()),
    );

    params.dbname = config.get_dbname().unwrap_or("postgres").to_owned();

    TestServer {
        label: "PGWEB_TEST_PG_URL".to_owned(),
        params,
    }
}
