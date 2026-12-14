#![allow(dead_code)]

use std::path::Path;

use pg_engine::server::databases::{self, NewDatabase};
use pg_engine::{Client, ConnectionParams, Error, Secret, connect};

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

/// The SSH server of the compose file, which reaches the PostgreSQL servers by their service names.
pub const BASTION: (&str, u16) = ("127.0.0.1", 5422);

/// The name `server` has behind the bastion, told by the port the compose file publishes it on.
pub fn service(server: &TestServer) -> &'static str {
    match server.params.port {
        5417 => "pg17",
        5418 => "pg18",
        5419 => "pg19",
        port => panic!("the tunnel tests need a server of docker/compose.yml, and there is none on port {port}"),
    }
}

/// A private key the bastion accepts, written by it when it starts.
pub fn ssh_key(file: &str) -> Secret {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docker/ssh")
        .join(file);

    Secret::new(std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "{}: {error}; start it with docker compose -f docker/compose.yml up -d --wait bastion",
            path.display()
        )
    }))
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

pub async fn open(params: &ConnectionParams) -> Client {
    connect(params).await.unwrap_or_else(|error| {
        panic!("{error}; start the servers with docker compose -f docker/compose.yml up -d --wait")
    })
}

/// A database of its own, so the schemas and tables a test makes never meet another test's.
pub struct Scratch {
    pub admin: Client,
    pub name: String,
    pub client: Client,
    pub params: ConnectionParams,
}

impl Scratch {
    pub async fn new(server: &TestServer, test: &str) -> Self {
        let admin = open(&server.params).await;
        let name = format!("pgweb_{test}_{}", std::process::id());

        databases::remove(&admin, &name, true).await.ok();
        databases::create(
            &admin,
            &NewDatabase {
                name: name.clone(),
                ..NewDatabase::default()
            },
        )
        .await
        .unwrap();

        let params = server.params.with_database(&name);
        let client = open(&params).await;

        Self {
            admin,
            name,
            client,
            params,
        }
    }

    pub async fn run(&self, sql: &str) {
        self.client
            .batch_execute(sql)
            .await
            .unwrap_or_else(|error| panic!("{sql}\n{error:?}"));
    }

    pub async fn finish(self) {
        drop(self.client);
        databases::remove(&self.admin, &self.name, true).await.unwrap();
    }
}

pub fn code<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    match result {
        Err(Error::Db(db)) => db.code,
        other => panic!("expected a database error, got {other:?}"),
    }
}
