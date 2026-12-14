//! The query builder page and the scripts it writes, against a real PostgreSQL server (see `connections.rs`).

mod common;

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use common::{Scratch, sign_in, value_of};

async fn write(app: &Application, session: &TestResponse, scratch: &Scratch, request: Value) -> TestResponse {
    app.post(format!("{}/query-builder/queries", scratch.page()))
        .with_cookies_from(session)
        .json(json!({ "payload": request.to_string() }))
        .header("accept", "application/json")
        .await
}

#[laravel::test]
async fn the_builder_is_for_signed_in_users_only(app: Application) {
    app.get("/databases/postgres/query-builder")
        .await
        .assert_redirect_to("/login");
    app.post("/databases/postgres/query-builder/queries")
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn it_writes_the_script_for_what_was_chosen(app: Application) {
    let scratch = Scratch::new("builder").await;
    let client = scratch.connect().await;

    client
        .batch_execute(
            "CREATE SCHEMA shop;
             CREATE TABLE shop.buyers (id int PRIMARY KEY, name text);
             CREATE TABLE shop.orders (
                 id int PRIMARY KEY,
                 buyer int CONSTRAINT orders_buyer REFERENCES shop.buyers
             );
             CREATE TABLE public.notes (id int);
             INSERT INTO shop.buyers VALUES (1, ' O''Brien '), (2, 'Ada');
             INSERT INTO shop.orders VALUES (10, 1), (11, 1), (12, 2)",
        )
        .await
        .unwrap();

    let session = sign_in(&app, "postgres", "postgres").await;
    let page = format!("{}/query-builder", scratch.page());
    let shown = app.get(&page).with_cookies_from(&session).await;

    shown.assert_inertia().component("QueryBuilder/Index");
    assert_eq!(value_of(&shown, "diagram")["tables"].as_array().unwrap().len(), 3);

    let narrowed = app
        .get(format!("{page}?schema=public"))
        .with_cookies_from(&session)
        .await;

    assert_eq!(value_of(&narrowed, "diagram")["tables"].as_array().unwrap().len(), 1);

    // The spaces around the value are part of it.
    let selection = json!({
        "tables": [
            { "schema": "shop", "name": "buyers", "join": null },
            {
                "schema": "shop",
                "name": "orders",
                "join": { "from": 0, "constraint": "orders_buyer", "toParent": false, "left": false },
            },
        ],
        "columns": [
            { "table": 0, "column": "name", "aggregate": null, "alias": null, "sort": "ascending" },
            { "table": 1, "column": "id", "aggregate": "count", "alias": "orders", "sort": null },
        ],
        "filters": [{ "table": 0, "column": "name", "operator": "equal", "value": " O'Brien " }],
        "matchAny": false,
        "distinct": false,
        "limit": 100,
    });
    let written = write(
        &app,
        &session,
        &scratch,
        json!({ "schema": "shop", "selection": selection }),
    )
    .await;

    written.assert_status(200);

    let sql = written.json()["sql"].as_str().unwrap().to_owned();
    let rows = client.query(sql.trim_end().trim_end_matches(';'), &[]).await.unwrap();

    assert_eq!(rows.len(), 1, "{sql}");
    assert_eq!(rows[0].get::<_, String>("name"), " O'Brien ");
    assert_eq!(rows[0].get::<_, i64>("orders"), 2);

    // A table outside the schema the page shows is not one of its choices.
    write(
        &app,
        &session,
        &scratch,
        json!({ "schema": "public", "selection": selection }),
    )
    .await
    .assert_status(422);
    write(&app, &session, &scratch, json!({ "selection": "nothing" }))
        .await
        .assert_status(422);

    drop(client);
    scratch.drop(&[]).await;
}
