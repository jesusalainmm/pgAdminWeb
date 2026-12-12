#![allow(dead_code)]

use std::cell::RefCell;

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use pg_engine::{Client, ConnectionParams, connect};
use serde_json::{Value, json};

pub fn port() -> String {
    std::env::var("PGWEB_TEST_PG_URL")
        .ok()
        .and_then(|url| {
            let (_, address) = url.rsplit_once('@')?;
            let (_, rest) = address.rsplit_once(':')?;

            Some(rest.split('/').next()?.to_owned())
        })
        .unwrap_or_else(|| "5417".to_owned())
}

pub fn login<'a>(user: &'a str, password: &'a str, port: &'a str) -> [(&'a str, &'a str); 4] {
    [
        ("host", "127.0.0.1"),
        ("port", port),
        ("username", user),
        ("password", password),
    ]
}

/// The connection epoch the page carries.
pub fn epoch(response: &TestResponse) -> String {
    let epoch = RefCell::new(String::new());

    response.assert_inertia().satisfies("epoch", |value: String| {
        *epoch.borrow_mut() = value;
        true
    });

    epoch.into_inner()
}

pub async fn sign_in(app: &Application, user: &str, password: &str) -> TestResponse {
    let port = port();

    app.post("/login").form(login(user, password, &port)).await
}

pub fn profile_form(name: &str, port: &str) -> serde_json::Value {
    json!({
        "name": name,
        "host": "127.0.0.1",
        "port": port.parse::<i32>().unwrap(),
        "username": "app_user",
        "password": "app_user",
        "dbname": "postgres",
        "ssl_mode": "prefer",
        "connect_timeout": 5,
    })
}

pub fn params(user: &str, password: &str) -> ConnectionParams {
    ConnectionParams::new("127.0.0.1", port().parse().unwrap(), user, password)
}

pub async fn admin() -> Client {
    connect(&params("postgres", "postgres"))
        .await
        .expect("start the servers with docker compose -f docker/compose.yml up -d --wait")
}

pub async fn exists(client: &Client, database: &str) -> bool {
    client
        .query_one(
            "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1)",
            &[&database],
        )
        .await
        .unwrap()
        .get(0)
}

/// A form submission from `page`: a refusal sends the browser back there with the errors, a success to wherever the handler says.
pub async fn post(app: &Application, session: &TestResponse, path: &str, page: &str, body: Value) -> TestResponse {
    app.post(path)
        .with_cookies_from(session)
        .from(page)
        .json(body)
        .header("x-inertia", "true")
        .header("accept", "text/html, application/xhtml+xml")
        .await
}

pub async fn put(app: &Application, session: &TestResponse, path: &str, page: &str, body: Value) -> TestResponse {
    app.put(path)
        .with_cookies_from(session)
        .from(page)
        .json(body)
        .header("x-inertia", "true")
        .header("accept", "text/html, application/xhtml+xml")
        .await
}

pub async fn delete(app: &Application, session: &TestResponse, path: &str, page: &str, body: Value) -> TestResponse {
    app.delete(path)
        .with_cookies_from(session)
        .from(page)
        .json(body)
        .header("x-inertia", "true")
        .header("accept", "text/html, application/xhtml+xml")
        .await
}

pub fn value_of(response: &TestResponse, prop: &str) -> Value {
    let found = std::cell::RefCell::new(Value::Null);

    response.assert_inertia().satisfies(prop, |value: Value| {
        *found.borrow_mut() = value;
        true
    });

    found.into_inner()
}

/// A database for one test, created empty and dropped (with whoever is still connected) when the test is done.
pub struct Scratch {
    pub admin: Client,
    pub database: String,
}

impl Scratch {
    pub async fn new(test: &str) -> Self {
        let admin = admin().await;
        let database = format!("pgweb_web_{test}_{}", std::process::id());

        // Each one on its own: neither can run inside the transaction a batch of several makes.
        admin
            .batch_execute(&format!(r#"DROP DATABASE IF EXISTS "{database}" WITH (FORCE)"#))
            .await
            .unwrap();
        admin
            .batch_execute(&format!(r#"CREATE DATABASE "{database}""#))
            .await
            .unwrap();

        Self { admin, database }
    }

    /// A connection of the superuser to the scratch database.
    pub async fn connect(&self) -> Client {
        connect(&params("postgres", "postgres").with_database(&self.database))
            .await
            .unwrap()
    }

    pub fn page(&self) -> String {
        format!("/databases/{}", self.database)
    }

    pub async fn drop(self, others: &[&str]) {
        for database in std::iter::once(self.database.as_str()).chain(others.iter().copied()) {
            self.admin
                .batch_execute(&format!(r#"DROP DATABASE IF EXISTS "{database}" WITH (FORCE)"#))
                .await
                .unwrap();
        }
    }
}
