//! The SQL editor over HTTP, against a real PostgreSQL server (see `connections.rs`). Every test works in a database
//! of its own, which it drops at the end.

mod common;

use std::time::Duration;

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use common::{Scratch, sign_in, value_of};

const TAB: &str = "tabone0123456789";
const OTHER_TAB: &str = "tabtwo0123456789";

async fn run(app: &Application, session: &TestResponse, scratch: &Scratch, request: Value) -> TestResponse {
    app.post(format!("{}/sql", scratch.page()))
        .with_cookies_from(session)
        .json(json!({ "payload": request.to_string() }))
        .header("accept", "application/json")
        .await
}

/// Runs `sql` in a tab and gives the answer, which must be a run.
async fn done(app: &Application, session: &TestResponse, scratch: &Scratch, tab: &str, sql: &str) -> Value {
    let response = run(
        app,
        session,
        scratch,
        json!({ "tab": tab, "sql": sql, "confirmed": true }),
    )
    .await;

    response.assert_status(200);

    let body = response.json();

    assert_eq!(body["status"], "done", "{sql}: {body}");

    body
}

async fn status(app: &Application, session: &TestResponse, scratch: &Scratch, tab: &str) -> Value {
    app.get(format!("{}/sql/sessions/{tab}", scratch.page()))
        .with_cookies_from(session)
        .await
        .json()
}

#[laravel::test]
async fn the_editor_is_for_signed_in_users_only(app: Application) {
    app.get("/sql").await.assert_redirect_to("/login");
    app.get("/databases/postgres/sql").await.assert_redirect_to("/login");
    app.post("/databases/postgres/sql")
        .json(json!({ "payload": "{}" }))
        .await
        .assert_redirect_to("/login");
    app.get("/databases/postgres/sql/completion")
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn the_page_opens_at_each_level_and_a_relation_starts_with_a_query_on_it(app: Application) {
    let scratch = Scratch::new("sql_pages").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;

    conn.batch_execute(r#"CREATE SCHEMA shop; CREATE TABLE shop."Orders" (id int)"#)
        .await
        .unwrap();

    app.get("/sql")
        .with_cookies_from(&session)
        .await
        .assert_redirect_to("/databases/postgres/sql");

    for (path, schema, initial) in [
        ("/sql".to_owned(), json!(null), json!(null)),
        ("/schemas/shop/sql".to_owned(), json!("shop"), json!(null)),
        (
            "/schemas/shop/tables/Orders/sql".to_owned(),
            json!("shop"),
            json!(r#"SELECT * FROM "shop"."Orders" LIMIT 100;"#),
        ),
    ] {
        let page = app
            .get(format!("{}{path}", scratch.page()))
            .with_cookies_from(&session)
            .await;

        page.assert_inertia().component("Sql/Editor");
        assert_eq!(value_of(&page, "initial"), initial, "{path}");
        assert_eq!(value_of(&page, "nav")["schema"], schema, "{path}");
    }

    for path in [
        "/databases/nothing_like_this/sql".to_owned(),
        format!("{}/schemas/ghost/sql", scratch.page()),
        format!("{}/schemas/shop/tables/ghost/sql", scratch.page()),
        format!("{}/schemas/shop/views/Orders/sql", scratch.page()),
        format!("{}/sql/completion", "/databases/nothing_like_this"),
    ] {
        app.get(&path).with_cookies_from(&session).await.assert_status(404);
    }

    let names = app
        .get(format!("{}/sql/completion", scratch.page()))
        .with_cookies_from(&session)
        .await
        .json();

    assert_eq!(
        names["tables"],
        json!([{ "schema": "shop", "name": "Orders", "columns": ["id"] }])
    );
    assert_eq!(names["defaultSchema"], "public");

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_script_runs_and_its_transaction_lives_between_requests(app: Application) {
    let scratch = Scratch::new("sql_runs").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let body = done(
        &app,
        &session,
        &scratch,
        TAB,
        "CREATE TABLE t (id int, name text);\nINSERT INTO t VALUES (1, 'uno');\n  SELECT * FROM t",
    )
    .await;

    assert_eq!(body["transaction"], "idle");
    assert_eq!(body["skipped"], 0);
    assert_eq!(body["lostTransaction"], false);
    assert_eq!(body["results"][1]["affected"], 1);
    assert_eq!(body["results"][2]["rows"], json!([["1", "uno"]]));
    assert_eq!(
        body["results"][2]["columns"][0],
        json!({ "name": "id", "dataType": "int4" })
    );

    let body = done(&app, &session, &scratch, TAB, "BEGIN; INSERT INTO t VALUES (2, 'dos')").await;

    assert_eq!(body["transaction"], "active");
    assert_eq!(
        status(&app, &session, &scratch, TAB).await,
        json!({ "transaction": "active", "running": false })
    );
    assert_eq!(status(&app, &session, &scratch, OTHER_TAB).await["transaction"], "idle");

    // Another tab has its own connection, which doesn't see what isn't committed.
    let other = done(&app, &session, &scratch, OTHER_TAB, "SELECT count(*) FROM t").await;

    assert_eq!(other["results"][0]["rows"], json!([["1"]]));

    let body = done(&app, &session, &scratch, TAB, "SELECT nope").await;

    assert_eq!(body["transaction"], "failed");
    assert_eq!(body["results"][0]["error"]["code"], "42703");

    let body = done(&app, &session, &scratch, TAB, "ROLLBACK; SELECT count(*) FROM t").await;

    assert_eq!(body["transaction"], "idle");
    assert_eq!(body["results"][1]["rows"], json!([["1"]]));

    // The row limit is the request's.
    let body = run(
        &app,
        &session,
        &scratch,
        json!({ "tab": TAB, "sql": "SELECT generate_series(1, 9)", "limit": 4 }),
    )
    .await
    .json();

    assert_eq!(body["results"][0]["rows"].as_array().unwrap().len(), 4);
    assert_eq!(body["results"][0]["hasMore"], true);
    assert_eq!(body["results"][0]["total"], 9);

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn nothing_that_destroys_data_runs_without_a_yes(app: Application) {
    let scratch = Scratch::new("sql_confirm").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let script = "SELECT 1;\nDELETE FROM t;\nDROP TABLE t";

    conn.batch_execute("CREATE TABLE t (id int); INSERT INTO t VALUES (1)")
        .await
        .unwrap();

    let body = run(&app, &session, &scratch, json!({ "tab": TAB, "sql": script }))
        .await
        .json();

    assert_eq!(body["status"], "confirm", "{body}");
    assert_eq!(
        body["statements"],
        json!([
            { "number": 2, "sql": "DELETE FROM t", "reasons": ["delete_all"] },
            { "number": 3, "sql": "DROP TABLE t", "reasons": ["drop"] },
        ])
    );

    let count: i64 = conn.query_one("SELECT count(*) FROM t", &[]).await.unwrap().get(0);

    assert_eq!(count, 1, "nothing ran, not even what came before");

    done(&app, &session, &scratch, TAB, script).await;
    assert!(conn.query_one("SELECT count(*) FROM t", &[]).await.is_err());

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn what_cannot_run_is_said_so_and_a_bad_request_is_refused(app: Application) {
    let scratch = Scratch::new("sql_refused").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let body = run(&app, &session, &scratch, json!({ "tab": TAB, "sql": "\\dt" }))
        .await
        .json();

    assert_eq!(body["status"], "refused", "{body}");
    assert!(
        body["error"].as_str().is_some_and(|text| text.contains("psql")),
        "{body}"
    );

    for request in [
        json!({ "tab": "short", "sql": "SELECT 1" }),
        json!({ "tab": "has spaces in it!", "sql": "SELECT 1" }),
        json!({ "sql": "SELECT 1" }),
    ] {
        run(&app, &session, &scratch, request).await.assert_status(422);
    }

    app.post("/databases/nothing_like_this/sql")
        .with_cookies_from(&session)
        .json(json!({ "payload": json!({ "tab": TAB, "sql": "SELECT 1" }).to_string() }))
        .await
        .assert_status(404);

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn the_editor_runs_with_the_privileges_of_who_signed_in(app: Application) {
    let scratch = Scratch::new("sql_denied").await;
    let session = sign_in(&app, "app_user", "app_user").await;
    let conn = scratch.connect().await;

    conn.batch_execute("CREATE TABLE secret (id int)").await.unwrap();

    let body = done(&app, &session, &scratch, TAB, "SELECT * FROM secret").await;

    assert_eq!(body["results"][0]["error"]["code"], "42501", "{body}");

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_running_script_can_be_cancelled_from_another_request(app: Application) {
    let scratch = Scratch::new("sql_cancel").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let slow = done(&app, &session, &scratch, TAB, "SELECT pg_sleep(30)");
    let stop = async {
        for _ in 0..200 {
            let waiting: i64 = scratch
                .admin
                .query_one(
                    "SELECT count(*) FROM pg_stat_activity WHERE datname = $1 AND wait_event = 'PgSleep'",
                    &[&scratch.database],
                )
                .await
                .unwrap()
                .get(0);

            if waiting > 0 {
                break;
            }

            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        assert_eq!(status(&app, &session, &scratch, TAB).await["running"], true);

        // The tab takes one script at a time.
        let second = run(&app, &session, &scratch, json!({ "tab": TAB, "sql": "SELECT 1" })).await;

        assert_eq!(second.json()["status"], "busy");

        app.post(format!("{}/sql/cancellations", scratch.page()))
            .with_cookies_from(&session)
            .json(json!({ "tab": TAB }))
            .await
            .assert_status(200);
    };
    let (body, ()) = tokio::time::timeout(Duration::from_secs(20), async { tokio::join!(slow, stop) })
        .await
        .expect("cancelled well before the sleep ends");

    assert_eq!(body["results"][0]["error"]["code"], "57014", "{body}");

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_plan_is_given_and_measuring_it_keeps_nothing(app: Application) {
    let scratch = Scratch::new("sql_plans").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let explain = async |request: Value| {
        app.post(format!("{}/sql/explanations", scratch.page()))
            .with_cookies_from(&session)
            .json(json!({ "payload": request.to_string() }))
            .header("accept", "application/json")
            .await
            .json()
    };

    conn.batch_execute("CREATE TABLE t (id int); INSERT INTO t VALUES (1), (2)")
        .await
        .unwrap();

    let body = explain(json!({ "tab": TAB, "sql": "DELETE FROM t", "analyze": true })).await;

    assert_eq!(body["status"], "plan", "{body}");
    assert_eq!(body["analyzed"], true);
    assert_eq!(body["error"], json!(null));

    let plan: Value = serde_json::from_str(body["plan"].as_str().unwrap()).unwrap();

    assert_eq!(plan[0]["Plan"]["Node Type"], "ModifyTable", "{plan}");
    assert!(plan[0]["Execution Time"].is_number(), "{plan}");

    let count: i64 = conn.query_one("SELECT count(*) FROM t", &[]).await.unwrap().get(0);

    assert_eq!(count, 2);

    let refused = explain(json!({ "tab": TAB, "sql": "SELECT 1; SELECT 2" })).await;

    assert_eq!(refused["status"], "refused", "{refused}");

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn what_runs_is_noted_for_its_login_encrypted_and_without_passwords(app: Application) {
    let scratch = Scratch::new("sql_history").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let role = format!("pgweb_history_{}", std::process::id());
    let history = async || app.get("/sql/history").with_cookies_from(&session).await.json();

    assert_eq!(history().await, json!([]));

    done(&app, &session, &scratch, TAB, "SELECT 1").await;
    done(
        &app,
        &session,
        &scratch,
        TAB,
        &format!("CREATE ROLE {role} PASSWORD 'very-secret-1'"),
    )
    .await;
    done(&app, &session, &scratch, TAB, "SELECT nope").await;
    // Nothing ran here, so there is nothing to note.
    run(&app, &session, &scratch, json!({ "tab": TAB, "sql": "DROP TABLE t" })).await;

    let entries = history().await;
    let entries = entries.as_array().unwrap();

    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["sql"], "SELECT nope");
    assert_eq!(entries[0]["succeeded"], false);
    assert_eq!(entries[1]["sql"], format!("CREATE ROLE {role} PASSWORD '***'"));
    assert_eq!(entries[2]["succeeded"], true);
    assert_eq!(entries[2]["database"], scratch.database);
    assert!(
        entries[2]["connection"]
            .as_str()
            .unwrap()
            .starts_with("postgres@127.0.0.1:")
    );

    let stored: Vec<String> = laravel::db::table("query_history").pluck("script").await.unwrap();

    assert!(stored.iter().all(|text| !text.contains("SELECT")), "{stored:?}");

    // Another login sees its own, and can't clear this one's.
    let other = sign_in(&app, "app_user", "app_user").await;

    assert_eq!(
        app.get("/sql/history").with_cookies_from(&other).await.json(),
        json!([])
    );
    app.delete("/sql/history")
        .with_cookies_from(&other)
        .await
        .assert_status(200);
    assert_eq!(history().await.as_array().unwrap().len(), 3);

    app.delete("/sql/history")
        .with_cookies_from(&session)
        .await
        .assert_status(200);
    assert_eq!(history().await, json!([]));

    scratch.admin.batch_execute(&format!("DROP ROLE {role}")).await.unwrap();
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn bookmarks_are_the_logins_own_and_named_once(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;
    let save = async |who: &TestResponse, name: &str| {
        let payload = json!({ "name": name, "database": "postgres", "sql": "  SELECT 1;\n" });

        app.post("/sql/bookmarks")
            .with_cookies_from(who)
            .json(json!({ "payload": payload.to_string() }))
            .header("accept", "application/json")
            .await
    };
    let list = async |who: &TestResponse| app.get("/sql/bookmarks").with_cookies_from(who).await.json();

    save(&session, " Ventas ").await.assert_status(200);
    save(&session, "Ventas").await.assert_status(422);
    save(&session, "  ").await.assert_status(422);

    let saved = list(&session).await;

    assert_eq!(saved[0]["name"], "Ventas");
    // Kept as written, blanks included.
    assert_eq!(saved[0]["sql"], "  SELECT 1;\n");

    let path = format!("/sql/bookmarks/{}", saved[0]["id"]);
    let other = sign_in(&app, "app_user", "app_user").await;

    assert_eq!(list(&other).await, json!([]));
    app.delete(&path).with_cookies_from(&other).await.assert_status(404);
    app.delete(&path).with_cookies_from(&session).await.assert_status(200);
    assert_eq!(list(&session).await, json!([]));
}

#[laravel::test]
async fn a_cell_of_a_result_is_changed_on_the_tab_that_showed_it(app: Application) {
    let scratch = Scratch::new("sql_changes").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let change = async |request: Value| {
        app.post(format!("{}/sql/changes", scratch.page()))
            .with_cookies_from(&session)
            .json(json!({ "payload": request.to_string() }))
            .header("accept", "application/json")
            .await
    };
    let request = |tab: &str, value: Value| {
        json!({
            "tab": tab,
            "schema": "public",
            "table": "t",
            "key": ["1"],
            "column": "name",
            "value": value,
            "returning": ["id", "name"],
        })
    };

    conn.batch_execute("CREATE TABLE t (id int PRIMARY KEY, name text); INSERT INTO t VALUES (1, 'uno')")
        .await
        .unwrap();

    // Nothing has run in this tab, so there is no connection to change anything on.
    let early = change(request(TAB, json!("x"))).await.json();

    assert_eq!(early["status"], "refused", "{early}");

    let body = done(&app, &session, &scratch, TAB, "SELECT name, id FROM t").await;
    let editable = &body["results"][0]["editable"];

    assert_eq!(editable["table"], "t", "{body}");
    assert_eq!(editable["key"], json!([1]), "{body}");

    // The blanks a person types are part of the value.
    let saved = change(request(TAB, json!("  dos  "))).await.json();

    assert_eq!(saved["status"], "saved", "{saved}");
    assert_eq!(saved["values"], json!(["1", "  dos  "]), "{saved}");
    assert_eq!(saved["transaction"], "idle", "{saved}");

    let cleared = change(request(TAB, Value::Null)).await.json();

    assert_eq!(cleared["values"], json!(["1", null]), "{cleared}");

    let row = conn.query_one("SELECT name FROM t", &[]).await.unwrap();

    assert_eq!(row.get::<_, Option<String>>(0), None);

    let mut other = request(TAB, json!("x"));

    other["column"] = json!("nope");

    assert_eq!(change(other).await.json()["status"], "refused");
    change(json!({ "tab": TAB })).await.assert_status(422);
    change(request("x", json!("x"))).await.assert_status(422);

    scratch.drop(&[]).await;
}
