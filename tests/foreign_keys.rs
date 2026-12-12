//! The values a foreign key column can take, asked of the table it points at, against a real PostgreSQL server (see
//! `connections.rs`). Every test works in a database of its own, which it drops at the end.

mod common;

use laravel::testing::prelude::*;
use serde_json::json;

use common::{Scratch, sign_in};

const SCHEMA: &str = "
    CREATE SCHEMA shop;
    CREATE TABLE shop.regions (id int PRIMARY KEY, name text);
    INSERT INTO shop.regions VALUES (1, 'North'), (2, 'South'), (3, 'East');
    CREATE TABLE shop.cities (id int PRIMARY KEY, name text);
    INSERT INTO shop.cities SELECT g, 'City ' || lpad(g::text, 2, '0') FROM generate_series(1, 30) g;
    CREATE TABLE shop.pairs (a int, b text, PRIMARY KEY (a, b));
    CREATE TABLE shop.visits (
        id serial PRIMARY KEY,
        region_id int REFERENCES shop.regions (id),
        city_id int REFERENCES shop.cities (id),
        a int, b text, note text,
        FOREIGN KEY (a, b) REFERENCES shop.pairs (a, b));
    CREATE VIEW shop.seen AS SELECT * FROM shop.visits;";

#[laravel::test]
async fn the_choices_are_for_signed_in_users_only(app: Application) {
    app.get("/databases/postgres/schemas/public/tables/x/references/y")
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn a_small_table_is_listed_and_a_large_one_is_searched(app: Application) {
    let scratch = Scratch::new("references").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let visits = format!("{}/schemas/shop/tables/visits/references", scratch.page());

    conn.batch_execute(SCHEMA).await.unwrap();

    let ask = async |column: &str, query: &str| {
        app.get(format!("{visits}/{column}{query}"))
            .with_cookies_from(&session)
            .await
    };

    let regions = ask("region_id", "").await;

    regions.assert_status(200);

    let regions = regions.json();

    assert_eq!(regions["target"], "shop.regions");
    assert_eq!(regions["labelColumn"], "name");
    assert_eq!(regions["complete"], true);
    assert_eq!(regions["hasMore"], false);
    assert_eq!(
        regions["items"],
        json!([
            { "value": "3", "label": "East" },
            { "value": "1", "label": "North" },
            { "value": "2", "label": "South" },
        ])
    );

    // Thirty values aren't brought: a person types.
    let cities = ask("city_id", "").await.json();

    assert_eq!(cities["complete"], false);
    assert_eq!(cities["hasMore"], true);
    assert_eq!(cities["items"], json!([]));

    let searched = ask("city_id", "?filter=city%2012&current=7").await.json();

    assert_eq!(searched["items"], json!([{ "value": "12", "label": "City 12" }]));
    assert_eq!(searched["current"], json!({ "value": "7", "label": "City 07" }));
    assert_eq!(searched["hasMore"], false);

    // Typing is checked against the table, not against what was listed.
    let there = ask("city_id", "?exact=27").await.json();
    let missing = ask("city_id", "?exact=31").await.json();
    let nonsense = ask("city_id", "?exact=abc").await.json();

    assert_eq!(there["found"], json!({ "value": "27", "label": "City 27" }));
    assert_eq!(missing["found"], json!(null));
    assert_eq!(nonsense["found"], json!(null));
    assert_eq!(missing["target"], "shop.cities");

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_column_that_is_not_a_foreign_key_of_its_own_has_nothing_to_choose(app: Application) {
    let scratch = Scratch::new("references_none").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());

    conn.batch_execute(SCHEMA).await.unwrap();

    // A plain column, a key of two columns, one that doesn't exist, a view (which has no foreign keys) and a
    // table that isn't there.
    for path in [
        "tables/visits/references/note",
        "tables/visits/references/a",
        "tables/visits/references/missing",
        "tables/visits/references/id",
        "views/seen/references/region_id",
        "tables/ghost/references/id",
        "views/visits/references/region_id",
    ] {
        app.get(format!("{base}/{path}"))
            .with_cookies_from(&session)
            .await
            .assert_status(404);
    }

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_target_the_user_cannot_read_is_said_so_and_does_not_break_the_page(app: Application) {
    let scratch = Scratch::new("references_denied").await;
    let session = sign_in(&app, "app_user", "app_user").await;
    let conn = scratch.connect().await;
    let visits = format!("{}/schemas/shop/tables/visits/references", scratch.page());

    conn.batch_execute(SCHEMA).await.unwrap();
    conn.batch_execute("REVOKE ALL ON SCHEMA shop FROM PUBLIC; REVOKE ALL ON ALL TABLES IN SCHEMA shop FROM PUBLIC")
        .await
        .unwrap();

    let response = app.get(format!("{visits}/region_id")).with_cookies_from(&session).await;

    response.assert_status(200);

    let body = response.json();

    assert!(
        body["error"]
            .as_str()
            .is_some_and(|text| text.starts_with("No tienes permiso")),
        "{body}"
    );
    assert!(body.get("items").is_none(), "{body}");

    scratch.drop(&[]).await;
}
