//! The login, the root-only connections overview and switching connections, against a real PostgreSQL server:
//! the one in `PGWEB_TEST_PG_URL` (what CI sets), or else the PostgreSQL 17 of `docker compose -f docker/compose.yml up -d --wait`.

use std::time::Duration;

use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

mod common;

use app::connections::Connections;
use app::models::{Account, ConnectionProfile};

use common::{epoch, login, port, profile_form, sign_in};

#[laravel::test]
async fn guests_are_sent_to_the_login(app: Application) {
    app.get("/").await.assert_redirect_to("/login");
    app.get("/connections").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn the_login_page_renders(app: Application) {
    app.get("/login")
        .await
        .assert_inertia()
        .component("Auth/Login")
        .equals("defaultHost", "127.0.0.1");
}

#[laravel::test]
async fn a_wrong_password_is_reported_on_the_form(app: Application) {
    let port = port();
    let failed = app
        .post("/login")
        .from("/login")
        .form(login("postgres", "not-the-password", &port))
        .await;

    failed
        .assert_redirect_back_with_errors(&["username"])
        .assert_session_missing("pg.key");

    app.get("/")
        .with_cookies_from(&failed)
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn a_host_outside_the_allowed_list_is_rejected(app: Application) {
    app.post("/login")
        .from("/login")
        .form([
            ("host", "10.0.0.5"),
            ("port", "5432"),
            ("username", "postgres"),
            ("password", "postgres"),
        ])
        .await
        .assert_redirect_back_with_errors(&["host"]);
}

#[laravel::test]
async fn repeated_failures_are_throttled(app: Application) {
    let port = port();

    for _ in 0..5 {
        app.post("/login")
            .with_ip([203, 0, 113, 9])
            .form(login("postgres", "wrong", &port))
            .await;
    }

    app.post("/login")
        .with_ip([203, 0, 113, 9])
        .form(login("postgres", "postgres", &port))
        .await
        .assert_too_many_requests();
}

#[laravel::test]
async fn a_root_signs_in_and_sees_the_connections(app: Application) {
    let signed_in = sign_in(&app, "postgres", "postgres").await;

    signed_in.assert_redirect_to("/").assert_session_present("pg.key");

    // The password lives encrypted in the session, never as typed.
    signed_in.assert_session_where("pg.principal", |sealed: String| !sealed.contains("postgres"));

    let home = app.get("/").with_cookies_from(&signed_in).await;

    home.assert_inertia()
        .component("Home")
        .has("server.versionText")
        .equals("connection.name", "Principal")
        .equals("isRoot", true);

    app.get("/connections")
        .with_cookies_from(&home)
        .await
        .assert_inertia()
        .component("Connections/Index")
        .has_count("profiles", 0)
        .equals("active", "principal");
}

#[laravel::test]
async fn a_user_without_root_cannot_manage_connections(app: Application) {
    let signed_in = sign_in(&app, "app_user", "app_user").await;

    signed_in.assert_redirect_to("/");

    let home = app.get("/").with_cookies_from(&signed_in).await;

    home.assert_inertia().component("Home").equals("isRoot", false);

    let overview = app.get("/connections").with_cookies_from(&home).await;

    overview.assert_forbidden();

    app.post("/active-connection")
        .with_cookies_from(&overview)
        .form([("connection", "principal")])
        .await
        .assert_forbidden();
}

#[laravel::test]
async fn profiles_keep_their_secrets_out_of_the_page(app: Application) {
    let port = port();
    let signed_in = sign_in(&app, "postgres", "postgres").await;
    let created = app
        .post("/connections")
        .with_cookies_from(&signed_in)
        .from("/connections")
        .json(profile_form("Aplicación", &port))
        .await;

    let listing = app.get("/connections").with_cookies_from(&created).await;

    listing
        .assert_inertia()
        .has_count("profiles", 1)
        .first("profiles", |profile| {
            profile
                .equals("name", "Aplicación")
                .equals("hasPassword", true)
                .missing("password")
                .missing("sslKey")
                .etc()
        });

    let stored = ConnectionProfile::query().first_or_fail().await.unwrap();

    assert_eq!(stored.password.as_deref().map(String::as_str), Some("app_user"));
}

#[laravel::test]
async fn a_profile_name_can_only_be_used_once(app: Application) {
    let port = port();
    let signed_in = sign_in(&app, "postgres", "postgres").await;
    let first = app
        .post("/connections")
        .with_cookies_from(&signed_in)
        .json(profile_form("Repetida", &port))
        .await;

    app.post("/connections")
        .with_cookies_from(&first)
        .json(profile_form("Repetida", &port))
        .await
        .assert_unprocessable();
}

#[laravel::test]
async fn opening_a_profile_switches_the_session(app: Application) {
    let port = port();
    let signed_in = sign_in(&app, "postgres", "postgres").await;
    let home = app.get("/").with_cookies_from(&signed_in).await;
    let before = epoch(&home);

    let created = app
        .post("/connections")
        .with_cookies_from(&home)
        .json(profile_form("Aplicación", &port))
        .await;
    let profile = ConnectionProfile::query().first_or_fail().await.unwrap();

    let switched = app
        .post("/active-connection")
        .with_cookies_from(&created)
        .form([("connection", format!("profile:{}", profile.id))])
        .await;

    switched.assert_redirect_to("/");

    let now = app.get("/").with_cookies_from(&switched).await;

    now.assert_inertia()
        .equals("connection.name", "Aplicación")
        .equals("connection.user", "app_user")
        // Still the root's session, so the overview stays reachable to go back.
        .equals("isRoot", true);

    assert_ne!(epoch(&now), before);

    // A tab still on the previous connection is told to reload instead of acting on the new one.
    let stale = app
        .get("/")
        .with_cookies_from(&now)
        .header("x-inertia", "true")
        .header("x-connection-epoch", &before)
        .await;

    stale.assert_status(409);
    assert!(stale.header("x-inertia-location").is_some_and(|url| url.ends_with('/')));

    app.get("/connections")
        .with_cookies_from(&now)
        .await
        .assert_inertia()
        .equals("active", format!("profile:{}", profile.id));
}

#[laravel::test]
async fn a_profile_does_not_need_a_database(app: Application) {
    let port = port();
    let signed_in = sign_in(&app, "postgres", "postgres").await;
    let mut form = profile_form("Sin base", &port);

    form["dbname"] = json!("");

    let created = app.post("/connections").with_cookies_from(&signed_in).json(form).await;
    let profile = ConnectionProfile::query().first_or_fail().await.unwrap();

    assert_eq!(profile.dbname, "");

    // Opening it lands on a database the login can enter.
    let switched = app
        .post("/active-connection")
        .with_cookies_from(&created)
        .form([("connection", format!("profile:{}", profile.id))])
        .await;

    switched.assert_redirect_to("/");

    app.get("/")
        .with_cookies_from(&switched)
        .await
        .assert_inertia()
        .equals("server.database", "postgres");
}

#[laravel::test]
async fn a_profile_cannot_be_deleted_while_it_is_active(app: Application) {
    let port = port();
    let signed_in = sign_in(&app, "postgres", "postgres").await;
    let created = app
        .post("/connections")
        .with_cookies_from(&signed_in)
        .json(profile_form("Aplicación", &port))
        .await;
    let profile = ConnectionProfile::query().first_or_fail().await.unwrap();
    let switched = app
        .post("/active-connection")
        .with_cookies_from(&created)
        .form([("connection", format!("profile:{}", profile.id))])
        .await;

    app.delete(format!("/connections/{}", profile.id))
        .with_cookies_from(&switched)
        .await;

    assert!(ConnectionProfile::find(profile.id).await.unwrap().is_some());
}

#[laravel::test]
async fn another_accounts_profile_is_not_found(app: Application) {
    let other = create!(Account {
        host: "elsewhere",
        port: 5432,
        username: "someone",
        last_login_at: None
    })
    .await
    .unwrap();
    let foreign = create!(ConnectionProfile {
        account_id: other.id,
        name: "Ajena",
        host: "elsewhere",
        port: 5432,
        username: "someone",
        dbname: "postgres",
        ssl_mode: "prefer",
        connect_timeout: 5,
        read_only: false,
        ssh_port: 22,
        ssh_auth: "password",
        ..
    })
    .await
    .unwrap();
    let signed_in = sign_in(&app, "postgres", "postgres").await;

    app.post("/active-connection")
        .with_cookies_from(&signed_in)
        .form([("connection", format!("profile:{}", foreign.id))])
        .await
        .assert_not_found();
}

#[laravel::test]
async fn a_form_can_be_tested_without_saving_it(app: Application) {
    let port = port();
    let signed_in = sign_in(&app, "postgres", "postgres").await;

    app.post("/connection-tests")
        .with_cookies_from(&signed_in)
        .json(profile_form("Prueba", &port))
        .await
        .assert_ok()
        .assert_json_path("ok", true);

    let mut wrong = profile_form("Prueba", &port);
    wrong["password"] = json!("nope");

    app.post("/connection-tests")
        .with_cookies_from(&signed_in)
        .json(wrong)
        .await
        .assert_ok()
        .assert_json_path("ok", false);

    assert!(ConnectionProfile::query().first().await.unwrap().is_none());
}

#[laravel::test]
async fn signing_out_ends_the_session(app: Application) {
    let signed_in = sign_in(&app, "postgres", "postgres").await;
    let out = app.post("/logout").with_cookies_from(&signed_in).await;

    out.assert_redirect_to("/login");

    app.get("/").with_cookies_from(&out).await.assert_redirect_to("/login");
}

#[laravel::test]
async fn the_connection_comes_back_after_the_process_forgets_it(app: Application) {
    let signed_in = sign_in(&app, "postgres", "postgres").await;
    let home = app.get("/").with_cookies_from(&signed_in).await;

    // What a restart or the idle sweep does to the live pools.
    let closed = app.resolve::<Connections>().await.close_idle(Duration::ZERO);

    assert_eq!(closed, 1);

    app.get("/")
        .with_cookies_from(&home)
        .await
        .assert_inertia()
        .component("Home")
        .equals("connection.name", "Principal");
}

#[laravel::test]
async fn a_typed_password_survives_a_reconnect(app: Application) {
    let port = port();
    let signed_in = sign_in(&app, "postgres", "postgres").await;
    let mut form = profile_form("Pide contraseña", &port);

    form.as_object_mut().unwrap().remove("password");
    form["clear_password"] = json!(true);

    let created = app.post("/connections").with_cookies_from(&signed_in).json(form).await;
    let profile = ConnectionProfile::query().first_or_fail().await.unwrap();

    assert!(profile.password.is_none());

    let target = format!("profile:{}", profile.id);

    // Without the password the profile can't be opened, and nothing changes.
    let refused = app
        .post("/active-connection")
        .with_cookies_from(&created)
        .from("/connections")
        .form([("connection", target.as_str())])
        .await;

    refused.assert_redirect_back_with_errors(&["password"]);

    let opened = app
        .post("/active-connection")
        .with_cookies_from(&refused)
        .form([("connection", target.as_str()), ("password", "app_user")])
        .await;

    opened.assert_redirect_to("/");

    app.resolve::<Connections>().await.close_idle(Duration::ZERO);

    app.get("/")
        .with_cookies_from(&opened)
        .await
        .assert_inertia()
        .equals("connection.user", "app_user");
}

#[laravel::test]
async fn editing_a_profile_keeps_its_password_unless_told_otherwise(app: Application) {
    let port = port();
    let signed_in = sign_in(&app, "postgres", "postgres").await;
    let created = app
        .post("/connections")
        .with_cookies_from(&signed_in)
        .json(profile_form("Aplicación", &port))
        .await;
    let profile = ConnectionProfile::query().first_or_fail().await.unwrap();
    let url = format!("/connections/{}", profile.id);

    let mut edit = profile_form("Renombrada", &port);

    edit.as_object_mut().unwrap().remove("password");

    let edited = app.put(&url).with_cookies_from(&created).json(edit.clone()).await;
    let after = ConnectionProfile::find_or_fail(profile.id).await.unwrap();

    assert_eq!(after.name, "Renombrada");
    assert_eq!(after.password.as_deref().map(String::as_str), Some("app_user"));

    edit["clear_password"] = json!(true);
    app.put(&url).with_cookies_from(&edited).json(edit).await;

    assert!(
        ConnectionProfile::find_or_fail(profile.id)
            .await
            .unwrap()
            .password
            .is_none()
    );
}

#[laravel::test]
async fn a_rejected_form_does_not_keep_the_private_key(app: Application) {
    let signed_in = sign_in(&app, "postgres", "postgres").await;

    // No name, so validation fails and the form's input is flashed back to the page.
    let rejected = app
        .post("/connections")
        .with_cookies_from(&signed_in)
        .from("/connections")
        .form([
            ("host", "127.0.0.1"),
            ("port", "5432"),
            ("username", "app_user"),
            ("dbname", "postgres"),
            ("ssl_mode", "prefer"),
            ("connect_timeout", "5"),
            ("ssl_key", "-----BEGIN PRIVATE KEY-----"),
        ])
        .await;

    rejected
        .assert_redirect_back_with_errors(&["name"])
        .assert_session_has_input("host", "127.0.0.1")
        .assert_session_missing_input("ssl_key");
}
