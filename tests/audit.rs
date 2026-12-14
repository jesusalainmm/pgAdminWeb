//! The audit log against a real PostgreSQL server (see `connections.rs`).

mod common;

use app::audit::action;
use app::http::middleware::changes;

use laravel::testing::prelude::*;
use serde_json::{Value, json};

use common::{Scratch, login, port, post, sign_in, value_of};

fn audited() -> Application {
    app::testing::configure().with_env("PGWEB_AUDIT", "true").create()
}

fn of<'a>(entries: &'a [Value], action: &str) -> Vec<&'a Value> {
    entries.iter().filter(|entry| entry["action"] == action).collect()
}

#[laravel::test(app = audited)]
async fn it_records_sign_ins_and_changes_without_their_secrets(app: Application) {
    let scratch = Scratch::new("audit").await;
    let port = port();

    app.post("/login")
        .form(login("postgres", "not-the-password-7781", &port))
        .from("/login")
        .await
        .assert_redirect_back_with_errors(&["username"]);

    let session = sign_in(&app, "postgres", "postgres").await;
    let page = scratch.page();
    let schemas = format!("{page}/schemas");

    post(&app, &session, &schemas, &page, json!({ "name": "shop" })).await;
    // The same schema again is refused by PostgreSQL.
    post(&app, &session, &schemas, &page, json!({ "name": "shop" }))
        .await
        .assert_redirect_back_with_errors(&["form"]);

    let script = json!({
        "tab": "0123456789abcdef",
        "sql": "SELECT 'a-value-9912'; SELECT 2; CREATE TABLE shop.t (id int)",
    });

    app.post(format!("{page}/sql"))
        .with_cookies_from(&session)
        .json(json!({ "payload": script.to_string() }))
        .header("accept", "application/json")
        .await
        .assert_status(200);

    // This one says no with a reply the page reads, not with an error: the tab has no connection yet.
    let change = json!({
        "tab": "fedcba9876543210", "schema": "shop", "table": "t", "key": ["1"],
        "column": "id", "value": "2", "returning": ["id"],
    });

    app.post(format!("{page}/sql/changes"))
        .with_cookies_from(&session)
        .json(json!({ "payload": change.to_string() }))
        .header("accept", "application/json")
        .await
        .assert_status(200);

    let shown = app.get("/audit").with_cookies_from(&session).await;

    shown.assert_inertia().component("Audit/Index");

    let entries = value_of(&shown, "entries");
    let text = entries.to_string();
    let entries = entries.as_array().unwrap();

    assert_eq!(
        of(entries, "Intento de inicio de sesión fallido")[0]["succeeded"],
        false
    );
    assert_eq!(of(entries, "Inició sesión")[0]["username"], "postgres");

    let created = of(entries, "Crear esquema");

    // The latest first.
    assert_eq!(created.len(), 2, "{text}");
    assert_eq!(created[0]["succeeded"], false, "{text}");
    assert_eq!(created[1]["succeeded"], true, "{text}");

    let ran = of(entries, "Ejecutar SQL");

    assert_eq!(ran[0]["detail"], "SELECT ×2, CREATE", "{text}");
    assert_eq!(ran[0]["succeeded"], true);
    assert_eq!(of(entries, "Editar un resultado")[0]["succeeded"], false, "{text}");
    assert!(!text.contains("not-the-password-7781"), "{text}");
    assert!(!text.contains("a-value-9912"), "{text}");

    let failed = app.get("/audit?failed=1").with_cookies_from(&session).await;

    assert!(
        value_of(&failed, "entries")
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["succeeded"] == false)
    );

    let nobody = app.get("/audit?user=nobody").with_cookies_from(&session).await;

    assert_eq!(value_of(&nobody, "entries"), json!([]));

    // Only root reads it.
    let other = sign_in(&app, "app_user", "app_user").await;

    app.get("/audit").with_cookies_from(&other).await.assert_status(403);

    scratch.drop(&[]).await;
}

// A new route that changes something would otherwise show in the log as its method and path.
#[laravel::test]
async fn every_change_has_a_name_in_the_log(app: Application) {
    // The routes of the web group: the framework's own, such as the workflow one, aren't audited.
    let audited: Vec<(String, String)> = app
        .routes()
        .iter()
        .filter(|route| route.middleware.iter().any(|name| name.contains("audit_changes")))
        .flat_map(|route| {
            let parts = route.uri.split('/');
            let path = parts
                .map(|part| if part.starts_with('{') { "x" } else { part })
                .collect::<Vec<_>>()
                .join("/");

            route.methods.iter().map(move |method| (method.clone(), path.clone()))
        })
        .filter(|(method, path)| changes(&method.parse().unwrap(), path))
        .collect();
    let unnamed: Vec<String> = audited
        .iter()
        .map(|(method, path)| (action(method, path), format!("{method} {path}")))
        .filter(|(name, request)| name == request)
        .map(|(_, request)| request)
        .collect();

    assert!(audited.len() > 50, "{audited:?}");
    assert_eq!(unnamed, Vec::<String>::new());
}

#[laravel::test]
async fn nothing_is_kept_unless_it_is_turned_on(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;
    let shown = app.get("/audit").with_cookies_from(&session).await;

    assert_eq!(value_of(&shown, "enabled"), false);
    assert_eq!(value_of(&shown, "entries"), json!([]));
    assert_eq!(value_of(&shown, "auditing"), false);
}
