//! The activity page: what each view shows, and cancelling and terminating other sessions, against a real
//! PostgreSQL server (see `connections.rs`).

mod common;

use std::time::Duration;

use laravel::testing::prelude::*;
use pg_engine::{Client, Error, connect};
use serde_json::{Value, json};

use common::{delete, params, post, sign_in, value_of};

const PAGE: &str = "/activity";

/// A superuser's session running a statement that only ends when somebody stops it.
async fn sleeper() -> (i32, tokio::task::JoinHandle<(Client, Result<(), String>)>) {
    let client = connect(&params("postgres", "postgres"))
        .await
        .expect("start the servers with docker compose -f docker/compose.yml up -d --wait");
    let pid: i32 = client
        .query_one("SELECT pg_catalog.pg_backend_pid()", &[])
        .await
        .unwrap()
        .get(0);
    let running = tokio::spawn(async move {
        let result = client
            .batch_execute("SELECT pg_catalog.pg_sleep(60) /* pgweb_web_sleeper */")
            .await
            .map_err(|error| match Error::from(error) {
                Error::Db(db) => db.code,
                other => other.to_string(),
            });

        (client, result)
    });

    (pid, running)
}

/// The session `pid` as the page lists it once it is running its statement.
async fn listed(app: &Application, session: &laravel::testing::TestResponse, pid: i32) -> Value {
    for _ in 0..200 {
        let page = app.get(PAGE).with_cookies_from(session).await;
        let found = value_of(&page, "snapshot")["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["pid"] == pid && entry["state"] == "active")
            .cloned();

        if let Some(entry) = found {
            return entry;
        }

        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    panic!("the session {pid} never showed as active");
}

#[laravel::test]
async fn the_activity_page_is_for_signed_in_users_only(app: Application) {
    app.get(PAGE).await.assert_redirect_to("/login");
    app.post("/activity/1/cancellation").await.assert_redirect_to("/login");
    app.delete("/activity/1").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn each_view_reads_its_own_figures(app: Application) {
    for (user, password) in [("postgres", "postgres"), ("app_user", "app_user")] {
        let session = sign_in(&app, user, password).await;

        for (view, prop) in [
            ("sessions", "sessions"),
            ("locks", "locks"),
            ("databases", "databases"),
            ("io", "rows"),
            ("server", "backgroundWriter"),
            ("replication", "slots"),
        ] {
            let page = app.get(format!("{PAGE}?view={view}")).with_cookies_from(&session).await;

            page.assert_inertia().component("Activity/Index");

            let snapshot = value_of(&page, "snapshot");

            assert_eq!(snapshot["view"], view, "{user}");
            assert!(!snapshot[prop].is_null(), "{user} {view}");
        }
    }

    let session = sign_in(&app, "postgres", "postgres").await;
    let page = app
        .get(format!("{PAGE}?view=nonsense&background=true"))
        .with_cookies_from(&session)
        .await;
    let snapshot = value_of(&page, "snapshot");

    assert_eq!(snapshot["view"], "sessions");
    assert_eq!(snapshot["background"], true);
    assert!(
        snapshot["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["backendType"] == "checkpointer")
    );
}

#[laravel::test]
async fn a_statement_is_cancelled_and_its_session_terminated(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;
    let (pid, running) = sleeper().await;
    let entry = listed(&app, &session, pid).await;

    assert!(entry["query"].as_str().unwrap().contains("pgweb_web_sleeper"));
    assert_eq!(entry["user"], "postgres");

    post(
        &app,
        &session,
        &format!("/activity/{pid}/cancellation"),
        PAGE,
        json!({}),
    )
    .await
    .assert_redirect_to(PAGE);

    let (client, result) = running.await.unwrap();

    assert_eq!(result, Err("57014".to_owned()));

    delete(&app, &session, &format!("/activity/{pid}"), PAGE, json!({}))
        .await
        .assert_redirect_to(PAGE);

    for _ in 0..200 {
        if client.batch_execute("SELECT 1").await.is_err() {
            break;
        }

        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    assert!(client.batch_execute("SELECT 1").await.is_err());
}

#[laravel::test]
async fn an_ordinary_role_cannot_terminate_somebody_elses_session(app: Application) {
    let session = sign_in(&app, "app_user", "app_user").await;
    let (pid, running) = sleeper().await;

    delete(&app, &session, &format!("/activity/{pid}"), PAGE, json!({}))
        .await
        .assert_redirect_back_with_errors(&["form"]);
    post(
        &app,
        &session,
        &format!("/activity/{pid}/cancellation"),
        PAGE,
        json!({}),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);

    assert!(!running.is_finished());

    let admin = common::admin().await;

    admin
        .query_one("SELECT pg_catalog.pg_terminate_backend($1)", &[&pid])
        .await
        .unwrap();
    let (_, result) = running.await.unwrap();

    assert!(result.is_err());
}
