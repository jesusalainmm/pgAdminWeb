//! Profiles that connect through SSH, against the bastion of `docker compose -f docker/compose.yml up -d --wait` and
//! the server behind it that `PGWEB_TEST_PG_URL` names (PostgreSQL 17 without it).

use std::time::Duration;

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

mod common;

use app::connections::Connections;
use app::models::ConnectionProfile;

use common::{port, profile_form, sign_in, value_of};

const BASTION_PORT: u16 = 5422;

/// The name the test server has behind the bastion, told by the port the compose file publishes it on.
fn service() -> &'static str {
    match port().as_str() {
        "5417" => "pg17",
        "5418" => "pg18",
        "5419" => "pg19",
        other => panic!("the tunnel tests need a server of docker/compose.yml, and there is none on port {other}"),
    }
}

fn private_key() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docker/ssh/client_ed25519"))
        .expect("start the bastion with docker compose -f docker/compose.yml up -d --wait")
}

async fn read_key(app: &Application, session: &TestResponse, port: u16) -> TestResponse {
    app.post("/ssh-host-keys")
        .with_cookies_from(session)
        .json(json!({ "ssh_host": "127.0.0.1", "ssh_port": port }))
        .header("accept", "application/json")
        .await
}

async fn fingerprint(app: &Application, session: &TestResponse) -> String {
    let response = read_key(app, session, BASTION_PORT).await;

    response.assert_ok().assert_json_path("ok", true);
    response.json()["fingerprint"].as_str().unwrap().to_owned()
}

/// A profile for the server behind the bastion, logging in to SSH with a password.
fn tunnel_form(name: &str, fingerprint: &str) -> Value {
    let mut form = profile_form(name, "5432");

    form["host"] = json!(service());
    form["ssh"] = json!(true);
    form["ssh_host"] = json!("127.0.0.1");
    form["ssh_port"] = json!(BASTION_PORT);
    form["ssh_user"] = json!("tunnel");
    form["ssh_auth"] = json!("password");
    form["ssh_password"] = json!("tunnel");
    form["ssh_host_key"] = json!(fingerprint);
    form
}

async fn profile() -> ConnectionProfile {
    ConnectionProfile::query().first_or_fail().await.unwrap()
}

#[laravel::test]
async fn the_fingerprint_is_read_by_root_without_logging_in(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;
    let shown = read_key(&app, &session, BASTION_PORT).await;

    shown
        .assert_ok()
        .assert_json_path("ok", true)
        .assert_json_path("algorithm", "ssh-ed25519");
    assert!(shown.json()["fingerprint"].as_str().unwrap().starts_with("SHA256:"));

    let nobody = read_key(&app, &session, 1).await;

    nobody.assert_ok().assert_json_path("ok", false);
    assert!(nobody.json()["message"].as_str().unwrap().contains("servidor SSH"));

    let other = sign_in(&app, "app_user", "app_user").await;

    read_key(&app, &other, BASTION_PORT).await.assert_forbidden();
}

#[laravel::test]
async fn a_profile_through_ssh_opens_reconnects_and_dumps(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;
    let mut form = tunnel_form("Tras el bastión", &fingerprint(&app, &session).await);

    form["username"] = json!("postgres");
    form["password"] = json!("postgres");
    form["ssh_auth"] = json!("key");
    form["ssh_key"] = json!(private_key());
    form.as_object_mut().unwrap().remove("ssh_password");

    let created = app.post("/connections").with_cookies_from(&session).json(form).await;
    let saved = profile().await;

    assert_eq!(saved.ssh_host.as_deref(), Some("127.0.0.1"));
    assert!(saved.ssh_password.is_none());
    assert!(saved.ssh_key.is_some());

    // The page learns that there is a key, never the key.
    let listing = app.get("/connections").with_cookies_from(&created).await;
    let shown = value_of(&listing, "profiles");

    assert_eq!(shown[0]["hasSshKey"], true);
    assert_eq!(shown[0]["sshHost"], "127.0.0.1");
    assert!(!shown.to_string().contains("PRIVATE KEY"));

    let target = format!("profile:{}", saved.id);
    let opened = app
        .post("/active-connection")
        .with_cookies_from(&listing)
        .form([("connection", target.as_str())])
        .await;

    opened.assert_redirect_to("/");

    let home = app.get("/").with_cookies_from(&opened).await;

    home.assert_inertia()
        .equals("connection.via", "127.0.0.1")
        .equals("connection.host", service());

    // What a restart does: the next request builds the tunnel again from the saved profile.
    app.resolve::<Connections>().await.close_idle(Duration::ZERO);

    let again = app.get("/").with_cookies_from(&home).await;

    again.assert_inertia().equals("connection.via", "127.0.0.1");

    // pg_dumpall is a program of its own, which goes through a port the tunnel lends it.
    let prepared = app
        .post("/exports")
        .with_cookies_from(&again)
        .json(json!({ "payload": json!({ "format": "dump" }).to_string() }))
        .header("accept", "application/json")
        .await;

    prepared.assert_ok();

    let body = prepared.json();

    assert_eq!(body["name"], format!("{}.roles.sql", service()));

    let file = app.get(body["url"].as_str().unwrap()).with_cookies_from(&again).await;

    file.assert_ok();
    assert!(file.text().contains("CREATE ROLE app_user"), "{}", file.text());

    // A copy of the profile goes the same way.
    app.post(format!("/connections/{}/copy", saved.id))
        .with_cookies_from(&again)
        .await;

    let copy = ConnectionProfile::query()
        .filter(ConnectionProfile::name.eq("Tras el bastión (copia)"))
        .first_or_fail()
        .await
        .unwrap();

    assert_eq!(copy.ssh_host_key, saved.ssh_host_key);
    assert_eq!(copy.ssh_key.as_deref(), saved.ssh_key.as_deref());
}

#[laravel::test]
async fn a_saved_ssh_secret_only_goes_to_the_server_it_was_saved_for(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;
    let fingerprint = fingerprint(&app, &session).await;
    let created = app
        .post("/connections")
        .with_cookies_from(&session)
        .json(tunnel_form("Con contraseña", &fingerprint))
        .await;
    let saved = profile().await;
    let url = format!("/connections/{}", saved.id);
    let mut edit = tunnel_form("Renombrada", &fingerprint);

    edit.as_object_mut().unwrap().remove("ssh_password");

    let edited = app.put(&url).with_cookies_from(&created).json(edit.clone()).await;
    let after = profile().await;

    assert_eq!(after.name, "Renombrada");
    assert_eq!(after.ssh_password.as_deref().map(String::as_str), Some("tunnel"));

    // Another key is another server: the password has to be typed for it.
    edit["ssh_host_key"] = json!(format!("SHA256:{}", "a".repeat(43)));

    let refused = app.put(&url).with_cookies_from(&edited).json(edit.clone()).await;

    refused.assert_unprocessable();
    assert!(
        refused.json()["errors"]["ssh_password"].is_array(),
        "{}",
        refused.text()
    );
    assert_eq!(profile().await.ssh_host_key, after.ssh_host_key);

    // Turning the tunnel off forgets all of it.
    edit["ssh"] = json!(false);
    edit["host"] = json!("127.0.0.1");
    app.put(&url).with_cookies_from(&edited).json(edit).await;

    let direct = profile().await;

    assert!(direct.ssh_host.is_none() && direct.ssh_password.is_none() && direct.ssh_host_key.is_none());
}

#[laravel::test]
async fn a_form_through_ssh_is_tested_and_its_secrets_are_taken_as_typed(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;
    let fingerprint = fingerprint(&app, &session).await;
    let test = async |form: Value| {
        app.post("/connection-tests")
            .with_cookies_from(&session)
            .json(form)
            .header("accept", "application/json")
            .await
    };

    test(tunnel_form("Prueba", &fingerprint))
        .await
        .assert_ok()
        .assert_json_path("ok", true);

    // Spaces around a password are part of it, so this one is wrong.
    let mut spaced = tunnel_form("Prueba", &fingerprint);

    spaced["ssh_password"] = json!(" tunnel ");

    let refused = test(spaced).await;

    refused.assert_ok().assert_json_path("ok", false);
    assert!(refused.json()["message"].as_str().unwrap().contains("rechazó"));

    let mut moved = tunnel_form("Prueba", &format!("SHA256:{}", "a".repeat(43)));

    moved["username"] = json!("app_user");

    let warned = test(moved).await;

    warned.assert_ok().assert_json_path("ok", false);
    assert!(warned.json()["message"].as_str().unwrap().contains(&fingerprint));
    assert!(ConnectionProfile::query().first().await.unwrap().is_none());
}

#[laravel::test]
async fn an_incomplete_tunnel_is_refused_and_its_secrets_are_not_kept(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;
    let rejected = app
        .post("/connections")
        .with_cookies_from(&session)
        .from("/connections")
        .form([
            ("name", "A medias"),
            ("host", "pg17"),
            ("port", "5432"),
            ("username", "app_user"),
            ("password", "app_user"),
            ("ssl_mode", "prefer"),
            ("connect_timeout", "5"),
            ("ssh", "1"),
            ("ssh_host", "127.0.0.1"),
            ("ssh_user", "tunnel"),
            ("ssh_auth", "key"),
            ("ssh_key", "-----BEGIN OPENSSH PRIVATE KEY-----"),
            ("ssh_key_passphrase", "tunnel phrase"),
            ("ssh_password", "tunnel"),
        ])
        .await;

    rejected
        .assert_redirect_back_with_errors(&["ssh_host_key"])
        .assert_session_has_input("ssh_host", "127.0.0.1")
        .assert_session_missing_input("ssh_key")
        .assert_session_missing_input("ssh_key_passphrase")
        .assert_session_missing_input("ssh_password");
    assert!(ConnectionProfile::query().first().await.unwrap().is_none());
}
