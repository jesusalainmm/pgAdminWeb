//! The navigation tree's JSON endpoints and the level pages, against a real PostgreSQL server (see `connections.rs`).

mod common;

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use pg_engine::{Client, ConnectionParams, connect};
use serde_json::{Value, json};

use common::{port, sign_in};

/// A schema of its own per test, with one of each kind the tests look at. Dropped when the test ends.
struct Fixture {
    admin: Client,
    schema: String,
}

impl Fixture {
    async fn new(test: &str) -> Self {
        let port = port().parse().unwrap();
        let admin = connect(&ConnectionParams::new("127.0.0.1", port, "postgres", "postgres"))
            .await
            .expect("start the servers with docker compose -f docker/compose.yml up -d --wait");
        let schema = format!("pgweb_nav_{test}_{}", std::process::id());

        admin
            .batch_execute(&format!(
                r#"DROP SCHEMA IF EXISTS "{schema}" CASCADE;
                   CREATE SCHEMA "{schema}";
                   GRANT USAGE ON SCHEMA "{schema}" TO PUBLIC;
                   CREATE TABLE "{schema}".users (id int PRIMARY KEY);
                   CREATE TABLE "{schema}".user_roles (id int);
                   CREATE VIEW "{schema}".active_users AS SELECT * FROM "{schema}".users;"#
            ))
            .await
            .unwrap();

        Self { admin, schema }
    }

    async fn drop(self) {
        self.admin
            .batch_execute(&format!(r#"DROP SCHEMA "{}" CASCADE"#, self.schema))
            .await
            .unwrap();
    }
}

async fn json_of(app: &Application, session: &TestResponse, path: &str) -> TestResponse {
    app.get(path)
        .with_cookies_from(session)
        .header("accept", "application/json")
        .await
}

fn body(response: &TestResponse) -> Value {
    serde_json::from_str(&response.text()).unwrap()
}

#[laravel::test]
async fn the_tree_is_for_signed_in_users_only(app: Application) {
    app.get("/tree/databases").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn the_tree_lists_databases_schemas_and_objects(app: Application) {
    let fixture = Fixture::new("tree").await;
    let schema = &fixture.schema;
    let session = sign_in(&app, "postgres", "postgres").await;

    let databases = json_of(&app, &session, "/tree/databases").await;

    databases.assert_ok();
    assert!(body(&databases).as_array().unwrap().contains(&json!("postgres")));

    let schemas = json_of(&app, &session, "/tree/databases/postgres/schemas").await;

    assert!(
        body(&schemas)
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["name"] == json!(schema) && entry["system"] == json!(false))
    );

    let counts = body(&json_of(&app, &session, &format!("/tree/databases/postgres/schemas/{schema}")).await);

    assert_eq!(counts[0], json!({ "kind": "tables", "count": 2 }));
    assert_eq!(counts[1], json!({ "kind": "views", "count": 1 }));

    let page = body(
        &json_of(
            &app,
            &session,
            &format!("/tree/databases/postgres/schemas/{schema}/tables?filter=USER&limit=1"),
        )
        .await,
    );

    assert_eq!(page["total"], 2);
    assert_eq!(
        page["items"],
        json!([{ "name": "user_roles", "detail": null, "id": null }])
    );

    // A filter is text, not a pattern: `_` doesn't match any character.
    let literal = body(
        &json_of(
            &app,
            &session,
            &format!("/tree/databases/postgres/schemas/{schema}/tables?filter=_"),
        )
        .await,
    );

    assert_eq!(literal["total"], 1);

    fixture.drop().await;
}

#[laravel::test]
async fn unknown_names_are_not_found(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;

    json_of(&app, &session, "/tree/databases/nope/schemas")
        .await
        .assert_not_found();
    json_of(&app, &session, "/tree/databases/postgres/schemas/nope")
        .await
        .assert_not_found();
    json_of(&app, &session, "/tree/databases/postgres/schemas/public/nonsense")
        .await
        .assert_not_found();
    // Template databases are not browsable.
    json_of(&app, &session, "/tree/databases/template0/schemas")
        .await
        .assert_not_found();
}

#[laravel::test]
async fn a_user_without_root_browses_what_they_can_use(app: Application) {
    let fixture = Fixture::new("user").await;
    let session = sign_in(&app, "app_user", "app_user").await;
    let schemas = body(&json_of(&app, &session, "/tree/databases/postgres/schemas").await);

    assert!(
        schemas
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["name"] == json!(fixture.schema))
    );

    fixture.drop().await;
}

#[laravel::test]
async fn level_pages_carry_where_they_are(app: Application) {
    let fixture = Fixture::new("pages").await;
    let schema = &fixture.schema;
    let session = sign_in(&app, "postgres", "postgres").await;

    app.get("/databases/postgres")
        .with_cookies_from(&session)
        .await
        .assert_inertia()
        .component("Databases/Show")
        .equals("nav.database", "postgres")
        .has("schemas");

    app.get(format!("/databases/postgres/schemas/{schema}"))
        .with_cookies_from(&session)
        .await
        .assert_inertia()
        .component("Schemas/Show")
        .equals("nav.schema", schema.as_str())
        .has_count("counts", 9);

    app.get(format!("/databases/postgres/schemas/{schema}/tables/users"))
        .with_cookies_from(&session)
        .await
        .assert_inertia()
        .component("Relations/Show")
        .equals("nav.object", "users")
        .equals("relation.kind", "tables")
        .equals("relation.owner", "postgres");

    // The kind in the URL has to be the object's own.
    app.get(format!("/databases/postgres/schemas/{schema}/views/users"))
        .with_cookies_from(&session)
        .await
        .assert_not_found();
    app.get(format!("/databases/postgres/schemas/{schema}/tables/missing"))
        .with_cookies_from(&session)
        .await
        .assert_not_found();
    app.get("/databases/nope")
        .with_cookies_from(&session)
        .await
        .assert_not_found();

    fixture.drop().await;
}

#[laravel::test]
async fn a_background_request_from_a_stale_tab_is_refused(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;

    app.get("/tree/databases")
        .with_cookies_from(&session)
        .header("x-connection-epoch", "an-old-epoch")
        .await
        .assert_status(409);
}
