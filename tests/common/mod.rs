#![allow(dead_code)]

use std::cell::RefCell;

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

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
