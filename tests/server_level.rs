//! The server-level pages and their changes: databases, roles, settings, extensions, tablespaces and encodings,
//! against a real PostgreSQL server (see `connections.rs`). Everything a test creates it also removes.

mod common;

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use pg_engine::server::{roles, settings};
use pg_engine::{Client, ConnectionParams, connect};
use serde_json::{Value, json};

use common::{port, sign_in};

fn params(user: &str, password: &str) -> ConnectionParams {
    ConnectionParams::new("127.0.0.1", port().parse().unwrap(), user, password)
}

async fn admin() -> Client {
    connect(&params("postgres", "postgres"))
        .await
        .expect("start the servers with docker compose -f docker/compose.yml up -d --wait")
}

/// A name that belongs to one test of one run.
fn name(test: &str) -> String {
    format!("pgweb_web_{test}_{}", std::process::id())
}

async fn exists(client: &Client, database: &str) -> bool {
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
async fn post(app: &Application, session: &TestResponse, path: &str, page: &str, body: Value) -> TestResponse {
    app.post(path)
        .with_cookies_from(session)
        .from(page)
        .json(body)
        .header("x-inertia", "true")
        .header("accept", "text/html, application/xhtml+xml")
        .await
}

async fn put(app: &Application, session: &TestResponse, path: &str, page: &str, body: Value) -> TestResponse {
    app.put(path)
        .with_cookies_from(session)
        .from(page)
        .json(body)
        .header("x-inertia", "true")
        .header("accept", "text/html, application/xhtml+xml")
        .await
}

async fn delete(app: &Application, session: &TestResponse, path: &str, page: &str, body: Value) -> TestResponse {
    app.delete(path)
        .with_cookies_from(session)
        .from(page)
        .json(body)
        .header("x-inertia", "true")
        .header("accept", "text/html, application/xhtml+xml")
        .await
}

fn value_of(response: &TestResponse, prop: &str) -> Value {
    let found = std::cell::RefCell::new(Value::Null);

    response.assert_inertia().satisfies(prop, |value: Value| {
        *found.borrow_mut() = value;
        true
    });

    found.into_inner()
}

#[laravel::test]
async fn the_server_pages_are_for_signed_in_users_only(app: Application) {
    for path in ["/roles", "/settings", "/extensions", "/tablespaces", "/encodings"] {
        app.get(path).await.assert_redirect_to("/login");
    }

    app.post("/databases")
        .json(json!({ "name": "x" }))
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn the_home_page_lists_the_databases_and_what_a_new_one_can_use(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;
    let home = app.get("/").with_cookies_from(&session).await;

    home.assert_inertia().component("Home").has("server");

    let databases = value_of(&home, "databases");
    let postgres = databases
        .as_array()
        .unwrap()
        .iter()
        .find(|database| database["name"] == "postgres")
        .unwrap();

    assert_eq!(postgres["owner"], "postgres");
    assert_eq!(postgres["encoding"], "UTF8");
    assert!(postgres["size"].as_i64().unwrap() > 0);
    assert!(
        databases
            .as_array()
            .unwrap()
            .iter()
            .any(|database| database["isTemplate"] == true)
    );

    let options = value_of(&home, "options");

    assert_eq!(options["canCreate"], true);
    assert!(options["encodings"].as_array().unwrap().contains(&json!("UTF8")));
    assert!(options["templates"].as_array().unwrap().contains(&json!("template0")));

    let plain = sign_in(&app, "app_user", "app_user").await;
    let home = app.get("/").with_cookies_from(&plain).await;

    assert_eq!(value_of(&home, "options")["canCreate"], false);
}

#[laravel::test]
async fn a_database_is_created_and_dropped_after_typing_its_name(app: Application) {
    let admin = admin().await;
    let database = name("db");
    let session = sign_in(&app, "postgres", "postgres").await;

    let _ = admin
        .batch_execute(&format!(r#"DROP DATABASE IF EXISTS "{database}""#))
        .await;

    post(
        &app,
        &session,
        "/databases",
        "/",
        json!({
            "name": database,
            "owner": "postgres",
            "template": "template0",
            "encoding": "UTF8",
            "locale_provider": "libc",
            "collation": "C",
            "ctype": "C",
            "connection_limit": 4,
            "tablespace": "",
        }),
    )
    .await
    .assert_redirect_to("/");

    assert!(exists(&admin, &database).await);

    post(&app, &session, "/databases", "/", json!({ "name": database }))
        .await
        .assert_redirect_back_with_errors(&["form"]);

    post(
        &app,
        &session,
        "/databases",
        "/",
        json!({ "name": database, "locale_provider": "nope" }),
    )
    .await
    .assert_redirect_back_with_errors(&["locale_provider"]);

    let wrong = delete(
        &app,
        &session,
        &format!("/databases/{database}"),
        "/",
        json!({ "confirm": "another" }),
    )
    .await;

    wrong.assert_redirect_back_with_errors(&["confirm"]);
    assert!(exists(&admin, &database).await, "a wrong confirmation drops nothing");

    delete(
        &app,
        &session,
        &format!("/databases/{database}"),
        "/",
        json!({ "confirm": database }),
    )
    .await
    .assert_redirect_to("/");

    assert!(!exists(&admin, &database).await);

    delete(
        &app,
        &session,
        "/databases/postgres",
        "/",
        json!({ "confirm": "postgres" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    assert!(exists(&admin, "postgres").await, "the session's own database stays");
}

#[laravel::test]
async fn a_database_in_use_is_dropped_only_when_forced(app: Application) {
    let admin = admin().await;
    let database = name("busy");
    let session = sign_in(&app, "postgres", "postgres").await;

    let _ = admin
        .batch_execute(&format!(r#"DROP DATABASE IF EXISTS "{database}" WITH (FORCE)"#))
        .await;
    admin
        .batch_execute(&format!(r#"CREATE DATABASE "{database}""#))
        .await
        .unwrap();

    let visitor = connect(&params("postgres", "postgres").with_database(&database))
        .await
        .unwrap();

    delete(
        &app,
        &session,
        &format!("/databases/{database}"),
        "/",
        json!({ "confirm": database }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    assert!(exists(&admin, &database).await);

    delete(
        &app,
        &session,
        &format!("/databases/{database}"),
        "/",
        json!({ "confirm": database, "force": true }),
    )
    .await
    .assert_redirect_to("/");
    assert!(!exists(&admin, &database).await);
    assert!(visitor.simple_query("SELECT 1").await.is_err());
}

#[laravel::test]
async fn a_role_is_created_edited_and_dropped(app: Application) {
    let admin = admin().await;
    let role = name("role");
    let session = sign_in(&app, "postgres", "postgres").await;

    let _ = roles::remove(&admin, &role).await;

    post(
        &app,
        &session,
        "/roles",
        "/roles",
        json!({
            "name": role,
            "login": true,
            "inherit": true,
            "connection_limit": 5,
            "password": "first-pass",
            "member_of": ["pg_read_all_data"],
            "admin_of": [],
        }),
    )
    .await
    .assert_redirect_to("/roles");

    connect(&params(&role, "first-pass"))
        .await
        .expect("the new role logs in with its password");

    let page = app.get("/roles").with_cookies_from(&session).await;

    page.assert_inertia().component("Roles/Index");

    let listed = value_of(&page, "roles");
    let created = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == json!(role))
        .unwrap();

    assert_eq!(created["login"], true);
    assert_eq!(created["connectionLimit"], 5);
    assert_eq!(created["memberOf"][0]["role"], "pg_read_all_data");
    assert!(created.get("password").is_none(), "no password in the page");
    assert!(!page.text().contains("first-pass"));

    put(
        &app,
        &session,
        &format!("/roles/{role}"),
        "/roles",
        json!({
            "name": role,
            "login": true,
            "inherit": true,
            "create_db": true,
            "connection_limit": 5,
            "password": "",
            "member_of": [],
        }),
    )
    .await
    .assert_redirect_to("/roles");

    connect(&params(&role, "first-pass"))
        .await
        .expect("a blank password keeps the old one");

    let edited = roles::list(&admin)
        .await
        .unwrap()
        .into_iter()
        .find(|entry| entry.name == role)
        .unwrap();

    assert!(edited.create_db && edited.member_of.is_empty());

    delete(
        &app,
        &session,
        &format!("/roles/{role}"),
        "/roles",
        json!({ "confirm": "not-it" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    delete(
        &app,
        &session,
        "/roles/postgres",
        "/roles",
        json!({ "confirm": "postgres" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    delete(
        &app,
        &session,
        &format!("/roles/{role}"),
        "/roles",
        json!({ "confirm": role }),
    )
    .await
    .assert_redirect_to("/roles");

    assert!(
        roles::list(&admin)
            .await
            .unwrap()
            .iter()
            .all(|entry| entry.name != role)
    );
}

#[laravel::test]
async fn a_login_without_privileges_sees_the_servers_refusal_on_the_form(app: Application) {
    let session = sign_in(&app, "app_user", "app_user").await;

    post(&app, &session, "/roles", "/roles", json!({ "name": name("nope") }))
        .await
        .assert_redirect_back_with_errors(&["form"]);
    post(&app, &session, "/databases", "/", json!({ "name": name("nope") }))
        .await
        .assert_redirect_back_with_errors(&["form"]);
    put(
        &app,
        &session,
        "/settings/work_mem",
        "/settings",
        json!({ "value": "8MB" }),
    )
    .await
    .assert_redirect_back_with_errors(&["value"]);
}

#[laravel::test]
async fn settings_are_listed_changed_reset_and_reloaded(app: Application) {
    let admin = admin().await;
    let session = sign_in(&app, "postgres", "postgres").await;

    settings::reset_system(&admin, "work_mem").await.unwrap();

    let page = app.get("/settings").with_cookies_from(&session).await;

    page.assert_inertia().component("Settings/Index");

    let all = value_of(&page, "settings");
    let work_mem = all
        .as_array()
        .unwrap()
        .iter()
        .find(|setting| setting["name"] == "work_mem")
        .unwrap();

    assert_eq!(work_mem["context"], "user");
    assert_eq!(work_mem["unit"], "kB");
    assert!(work_mem["autoValue"].is_null());

    put(
        &app,
        &session,
        "/settings/work_mem",
        "/settings",
        json!({ "value": "16MB" }),
    )
    .await
    .assert_redirect_to("/settings");

    let changed = settings::list(&admin).await.unwrap();

    assert_eq!(
        changed
            .iter()
            .find(|setting| setting.name == "work_mem")
            .unwrap()
            .auto_value
            .as_deref(),
        Some("16MB")
    );

    put(
        &app,
        &session,
        "/settings/work_mem",
        "/settings",
        json!({ "value": "lots" }),
    )
    .await
    .assert_redirect_back_with_errors(&["value"]);
    put(
        &app,
        &session,
        "/settings/no_such_setting",
        "/settings",
        json!({ "value": "1" }),
    )
    .await
    .assert_redirect_back_with_errors(&["value"]);

    post(&app, &session, "/settings/reload", "/settings", json!({}))
        .await
        .assert_redirect_to("/settings");

    delete(&app, &session, "/settings/work_mem", "/settings", json!({}))
        .await
        .assert_redirect_to("/settings");

    assert!(
        settings::list(&admin)
            .await
            .unwrap()
            .iter()
            .find(|setting| setting.name == "work_mem")
            .unwrap()
            .auto_value
            .is_none()
    );
    settings::reload(&admin).await.unwrap();
}

#[laravel::test]
async fn extensions_belong_to_the_database_they_are_asked_for(app: Application) {
    let admin = admin().await;
    let database = name("ext");
    let session = sign_in(&app, "postgres", "postgres").await;

    let _ = admin
        .batch_execute(&format!(r#"DROP DATABASE IF EXISTS "{database}" WITH (FORCE)"#))
        .await;
    admin
        .batch_execute(&format!(r#"CREATE DATABASE "{database}""#))
        .await
        .unwrap();

    let installed = |extensions: &Value| {
        extensions
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["name"] == "pg_trgm")
            .unwrap()["installedVersion"]
            .clone()
    };

    let page = app
        .get(format!("/extensions?database={database}"))
        .with_cookies_from(&session)
        .await;

    page.assert_inertia()
        .component("Extensions/Index")
        .equals("database", database.as_str());
    assert!(installed(&value_of(&page, "extensions")).is_null());
    assert!(
        value_of(&page, "databases")
            .as_array()
            .unwrap()
            .contains(&json!(database))
    );
    assert!(
        value_of(&page, "schemas")
            .as_array()
            .unwrap()
            .contains(&json!("public"))
    );

    post(
        &app,
        &session,
        &format!("/extensions?database={database}"),
        format!("/extensions?database={database}").as_str(),
        json!({ "name": "pg_trgm", "schema": "public" }),
    )
    .await
    .assert_redirect_to(format!("/extensions?database={database}").as_str());

    let page = app
        .get(format!("/extensions?database={database}"))
        .with_cookies_from(&session)
        .await;

    assert!(!installed(&value_of(&page, "extensions")).is_null());

    let elsewhere = app.get("/extensions").with_cookies_from(&session).await;

    assert!(
        installed(&value_of(&elsewhere, "extensions")).is_null(),
        "the login's own database is untouched"
    );

    put(
        &app,
        &session,
        &format!("/extensions/pg_trgm?database={database}"),
        format!("/extensions?database={database}").as_str(),
        json!({}),
    )
    .await
    .assert_redirect_to(format!("/extensions?database={database}").as_str());
    post(
        &app,
        &session,
        &format!("/extensions?database={database}"),
        format!("/extensions?database={database}").as_str(),
        json!({ "name": "no_such_extension" }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);
    delete(
        &app,
        &session,
        &format!("/extensions/pg_trgm?database={database}"),
        format!("/extensions?database={database}").as_str(),
        json!({ "confirm": "other" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    delete(
        &app,
        &session,
        &format!("/extensions/pg_trgm?database={database}"),
        format!("/extensions?database={database}").as_str(),
        json!({ "confirm": "pg_trgm" }),
    )
    .await
    .assert_redirect_to(format!("/extensions?database={database}").as_str());

    let page = app
        .get(format!("/extensions?database={database}"))
        .with_cookies_from(&session)
        .await;

    assert!(installed(&value_of(&page, "extensions")).is_null());

    app.get("/extensions?database=no_such_database")
        .with_cookies_from(&session)
        .await
        .assert_not_found();

    admin
        .batch_execute(&format!(r#"DROP DATABASE "{database}" WITH (FORCE)"#))
        .await
        .unwrap();
}

#[laravel::test]
async fn tablespaces_and_encodings_have_their_pages(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;
    let spaces = app.get("/tablespaces").with_cookies_from(&session).await;

    spaces.assert_inertia().component("Tablespaces/Index");
    assert!(
        value_of(&spaces, "tablespaces")
            .as_array()
            .unwrap()
            .iter()
            .any(|space| space["name"] == "pg_default")
    );

    let page = app.get("/encodings?filter=posix").with_cookies_from(&session).await;

    page.assert_inertia()
        .component("Encodings/Index")
        .equals("filter", "posix")
        .equals("page", 1);
    assert!(value_of(&page, "collations")["total"].as_i64().unwrap() >= 1);
    assert!(
        value_of(&page, "encodings")
            .as_array()
            .unwrap()
            .iter()
            .any(|encoding| encoding["name"] == "UTF8" && encoding["server"] == true)
    );

    let literal = app.get("/encodings?filter=%25").with_cookies_from(&session).await;

    assert_eq!(
        value_of(&literal, "collations")["total"],
        0,
        "% is text, not a wildcard"
    );
}
