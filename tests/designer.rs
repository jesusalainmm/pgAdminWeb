//! The designer page and the positions it keeps, against a real PostgreSQL server (see `connections.rs`).

mod common;

use laravel::testing::prelude::*;
use serde_json::{Value, json};

use common::{Scratch, delete, post, sign_in, value_of};

fn positions(entries: Value) -> Value {
    json!({ "payload": entries.to_string() })
}

#[laravel::test]
async fn the_designer_is_for_signed_in_users_only(app: Application) {
    app.get("/databases/postgres/designer")
        .await
        .assert_redirect_to("/login");
    app.post("/databases/postgres/designer/layout")
        .await
        .assert_redirect_to("/login");
    app.delete("/databases/postgres/designer/layout")
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn it_draws_the_tables_and_remembers_where_they_were_left(app: Application) {
    let scratch = Scratch::new("designer").await;

    scratch
        .connect()
        .await
        .batch_execute(
            "CREATE SCHEMA shop;
             CREATE TABLE shop.buyers (id int PRIMARY KEY);
             CREATE TABLE shop.orders (id int PRIMARY KEY, buyer int REFERENCES shop.buyers);
             CREATE TABLE public.notes (id int)",
        )
        .await
        .unwrap();

    let session = sign_in(&app, "postgres", "postgres").await;
    let page = format!("{}/designer", scratch.page());
    let layout = format!("{page}/layout");
    let shown = app.get(&page).with_cookies_from(&session).await;

    shown.assert_inertia().component("Designer/Index");
    assert_eq!(value_of(&shown, "positions"), json!({}));
    assert_eq!(value_of(&shown, "diagram")["tables"].as_array().unwrap().len(), 3);
    assert_eq!(value_of(&shown, "diagram")["foreignKeys"][0]["targetTable"], "buyers");

    let narrowed = app
        .get(format!("{page}?schema=public"))
        .with_cookies_from(&session)
        .await;

    assert_eq!(value_of(&narrowed, "diagram")["tables"][0]["name"], "notes");
    assert_eq!(value_of(&narrowed, "schema"), "public");

    post(
        &app,
        &session,
        &layout,
        &page,
        positions(json!({ "shop/buyers": [10, 20], "shop/orders": [300, 20] })),
    )
    .await
    .assert_ok();
    // A later move of one table leaves the others where they were.
    post(
        &app,
        &session,
        &layout,
        &page,
        positions(json!({ "shop/orders": [400, 25] })),
    )
    .await
    .assert_ok();

    let shown = app.get(&page).with_cookies_from(&session).await;

    assert_eq!(
        value_of(&shown, "positions"),
        json!({ "shop/buyers": [10.0, 20.0], "shop/orders": [400.0, 25.0] })
    );

    // Another login keeps its own drawing.
    let other = sign_in(&app, "app_user", "app_user").await;
    let shown = app.get(&page).with_cookies_from(&other).await;

    assert_eq!(value_of(&shown, "positions"), json!({}));

    post(&app, &session, &layout, &page, json!({ "payload": "[1, 2]" }))
        .await
        .assert_redirect_back_with_errors(&["payload"]);

    delete(&app, &session, &layout, &page, json!({})).await.assert_ok();

    let shown = app.get(&page).with_cookies_from(&session).await;

    assert_eq!(value_of(&shown, "positions"), json!({}));

    app.get("/databases/no_such_database/designer")
        .with_cookies_from(&session)
        .await
        .assert_not_found();

    scratch.drop(&[]).await;
}
