//! The database and schema pages and their changes, against a real PostgreSQL server (see `connections.rs`).
//! Every test works in a database of its own, which it drops at the end.

mod common;

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use pg_engine::privileges::{self, Target};
use pg_engine::server::databases;
use pg_engine::{Client, connect, schemas};
use serde_json::{Value, json};

use common::{admin, delete, exists, params, post, put, sign_in, value_of};

/// A database for one test, created empty and dropped (with whoever is still connected) when the test is done.
struct Scratch {
    admin: Client,
    database: String,
}

impl Scratch {
    async fn new(test: &str) -> Self {
        let admin = admin().await;
        let database = format!("pgweb_web_{test}_{}", std::process::id());

        // Each one on its own: neither can run inside the transaction a batch of several makes.
        admin
            .batch_execute(&format!(r#"DROP DATABASE IF EXISTS "{database}" WITH (FORCE)"#))
            .await
            .unwrap();
        admin
            .batch_execute(&format!(r#"CREATE DATABASE "{database}""#))
            .await
            .unwrap();

        Self { admin, database }
    }

    /// A connection of the superuser to the scratch database.
    async fn connect(&self) -> Client {
        connect(&params("postgres", "postgres").with_database(&self.database))
            .await
            .unwrap()
    }

    fn page(&self) -> String {
        format!("/databases/{}", self.database)
    }

    async fn drop(self, others: &[&str]) {
        for database in std::iter::once(self.database.as_str()).chain(others.iter().copied()) {
            self.admin
                .batch_execute(&format!(r#"DROP DATABASE IF EXISTS "{database}" WITH (FORCE)"#))
                .await
                .unwrap();
        }
    }
}

async fn json_of(app: &Application, session: &TestResponse, path: &str) -> TestResponse {
    app.get(path)
        .with_cookies_from(session)
        .header("accept", "application/json")
        .await
}

fn names(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap())
        .collect()
}

#[laravel::test]
async fn the_structure_pages_are_for_signed_in_users_only(app: Application) {
    for path in [
        "/databases/postgres/operations",
        "/databases/postgres/privileges",
        "/databases/postgres/schemas/public",
        "/databases/postgres/schemas/public/operations",
        "/databases/postgres/schemas/public/privileges",
        "/databases/postgres/schemas/public/ddl",
    ] {
        app.get(path).await.assert_redirect_to("/login");
    }

    app.post("/databases/postgres/schemas")
        .json(json!({ "name": "x" }))
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn the_database_page_lists_its_schemas_with_what_each_holds(app: Application) {
    let session = sign_in(&app, "postgres", "postgres").await;
    let page = app.get("/databases/postgres").with_cookies_from(&session).await;

    page.assert_inertia().component("Databases/Show");

    let details = value_of(&page, "details");

    assert_eq!(details["name"], "postgres");
    assert_eq!(details["owner"], "postgres");

    let listed = value_of(&page, "schemas");
    let public = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|schema| schema["name"] == "public")
        .unwrap();

    assert_eq!(public["system"], false);
    assert_eq!(public["canUse"], true);
    assert!(
        listed
            .as_array()
            .unwrap()
            .iter()
            .any(|schema| schema["name"] == "information_schema" && schema["system"] == true)
    );
    assert!(
        value_of(&page, "owners")
            .as_array()
            .unwrap()
            .contains(&json!("app_user"))
    );

    app.get("/databases/no_such_database")
        .with_cookies_from(&session)
        .await
        .assert_status(404);
}

#[laravel::test]
async fn a_schema_is_created_renamed_commented_and_dropped_after_typing_its_name(app: Application) {
    let scratch = Scratch::new("schema").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let page = scratch.page();
    let conn = scratch.connect().await;

    post(
        &app,
        &session,
        &format!("{page}/schemas"),
        &page,
        json!({ "name": "ventas", "owner": "app_user" }),
    )
    .await
    .assert_redirect_to(&page);

    let created = schemas::get(&conn, "ventas").await.unwrap().unwrap();

    assert_eq!(created.owner, "app_user");

    post(
        &app,
        &session,
        &format!("{page}/schemas"),
        &page,
        json!({ "name": "ventas" }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);

    let operations = format!("{page}/schemas/ventas/operations");

    put(
        &app,
        &session,
        &format!("{page}/schemas/ventas"),
        &operations,
        json!({ "name": "pg_nope", "owner": "app_user" }),
    )
    .await
    .assert_redirect_back_with_errors(&["name"]);

    put(
        &app,
        &session,
        &format!("{page}/schemas/ventas"),
        &operations,
        json!({ "name": "pedidos", "owner": "postgres", "comment": "Lo que se vendió" }),
    )
    .await
    .assert_redirect_to(format!("{page}/schemas/pedidos"));

    let renamed = app
        .get(format!("{page}/schemas/pedidos"))
        .with_cookies_from(&session)
        .await;

    renamed.assert_inertia().component("Schemas/Show");

    let details = value_of(&renamed, "details");

    assert_eq!(details["owner"], "postgres");
    assert_eq!(details["comment"], "Lo que se vendió");
    app.get(format!("{page}/schemas/ventas"))
        .with_cookies_from(&session)
        .await
        .assert_status(404);

    // A blank comment removes it.
    put(
        &app,
        &session,
        &format!("{page}/schemas/pedidos"),
        &operations,
        json!({ "name": "pedidos", "owner": "postgres", "comment": "" }),
    )
    .await
    .assert_redirect_to(format!("{page}/schemas/pedidos"));
    assert_eq!(schemas::get(&conn, "pedidos").await.unwrap().unwrap().comment, None);

    conn.batch_execute("CREATE TABLE pedidos.lines (id int)").await.unwrap();

    let schema = format!("{page}/schemas/pedidos");

    delete(&app, &session, &schema, &page, json!({ "confirm": "otro" }))
        .await
        .assert_redirect_back_with_errors(&["confirm"]);
    delete(&app, &session, &schema, &page, json!({ "confirm": "pedidos" }))
        .await
        .assert_redirect_back_with_errors(&["confirm"]);
    assert!(
        schemas::get(&conn, "pedidos").await.unwrap().is_some(),
        "PostgreSQL refuses a schema that holds tables"
    );

    delete(
        &app,
        &session,
        &schema,
        &page,
        json!({ "confirm": "pedidos", "cascade": true }),
    )
    .await
    .assert_redirect_to(&page);
    assert!(schemas::get(&conn, "pedidos").await.unwrap().is_none());

    // The system schemas stay, however they are asked for.
    for system in ["information_schema", "pg_catalog"] {
        let path = format!("{page}/schemas/{system}");

        delete(
            &app,
            &session,
            &path,
            &page,
            json!({ "confirm": system, "cascade": true }),
        )
        .await
        .assert_redirect_back_with_errors(&["confirm"]);
        put(&app, &session, &path, &page, json!({ "name": "renamed" }))
            .await
            .assert_redirect_back_with_errors(&["name"]);
    }

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn the_structure_lists_filters_and_pages_the_relations(app: Application) {
    let scratch = Scratch::new("list").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;

    conn.batch_execute(
        "CREATE SCHEMA s;
         CREATE TABLE s.a_one (id serial PRIMARY KEY);
         CREATE TABLE s.a_two (id int);
         CREATE TABLE s.b_three (id int);
         CREATE VIEW s.v_all AS SELECT id FROM s.a_two;
         CREATE SEQUENCE s.seq_x;
         COMMENT ON TABLE s.a_one IS 'La primera';
         INSERT INTO s.a_two VALUES (1);
         ANALYZE s.a_two",
    )
    .await
    .unwrap();

    let schema = format!("{}/schemas/s", scratch.page());
    let all = app.get(&schema).with_cookies_from(&session).await;

    all.assert_inertia().component("Schemas/Show");

    let objects = value_of(&all, "objects");

    assert_eq!(objects["total"], 6);
    assert_eq!(
        names(&objects["items"]),
        ["a_one", "a_one_id_seq", "a_two", "b_three", "seq_x", "v_all"]
    );

    let a_one = &objects["items"][0];

    assert_eq!(a_one["kind"], "tables");
    assert_eq!(a_one["comment"], "La primera");
    assert_eq!(a_one["owner"], "postgres");
    assert!(a_one["size"].as_i64().unwrap() > 0);
    assert_eq!(objects["items"][2]["estimatedRows"], 1);
    assert_eq!(value_of(&all, "query")["page"], 1);

    let views = value_of(
        &app.get(format!("{schema}?kind=views"))
            .with_cookies_from(&session)
            .await,
        "objects",
    );

    assert_eq!(names(&views["items"]), ["v_all"]);

    let filtered = app.get(format!("{schema}?filter=a_")).with_cookies_from(&session).await;

    // `_` is text, not a wildcard: `a_one`, `a_two` and `a_one_id_seq` only.
    assert_eq!(
        names(&value_of(&filtered, "objects")["items"]),
        ["a_one", "a_one_id_seq", "a_two"]
    );
    assert_eq!(value_of(&filtered, "query")["filter"], "a_");

    // A page past the end shows the last one.
    let beyond = app.get(format!("{schema}?page=9")).with_cookies_from(&session).await;

    assert_eq!(value_of(&beyond, "objects")["total"], 6);
    assert_eq!(value_of(&beyond, "objects")["items"].as_array().unwrap().len(), 6);
    assert_eq!(value_of(&beyond, "query")["page"], 1);

    // A kind that has no page of relations lists them all.
    let odd = app
        .get(format!("{schema}?kind=functions"))
        .with_cookies_from(&session)
        .await;

    assert_eq!(value_of(&odd, "objects")["total"], 6);
    assert_eq!(value_of(&odd, "query")["kind"], Value::Null);

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn tables_are_emptied_and_objects_dropped_together_after_confirming(app: Application) {
    let scratch = Scratch::new("bulk").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let page = format!("{}/schemas/s", scratch.page());

    conn.batch_execute(
        "CREATE SCHEMA s;
         CREATE TABLE s.parent (id serial PRIMARY KEY);
         CREATE TABLE s.child (id serial PRIMARY KEY, parent_id int REFERENCES s.parent);
         CREATE TABLE s.loose (id serial);
         CREATE VIEW s.v AS SELECT id FROM s.loose;
         INSERT INTO s.parent DEFAULT VALUES;
         INSERT INTO s.child (parent_id) VALUES (1);
         INSERT INTO s.loose DEFAULT VALUES",
    )
    .await
    .unwrap();

    let rows = async |table: &str| -> i64 {
        conn.query_one(&format!("SELECT count(*) FROM s.{table}"), &[])
            .await
            .unwrap()
            .get(0)
    };
    let truncations = format!("{page}/truncations");

    post(
        &app,
        &session,
        &truncations,
        &page,
        json!({ "tables": ["parent"], "confirm": "nope" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    post(
        &app,
        &session,
        &truncations,
        &page,
        json!({ "tables": [], "confirm": "x" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);

    // `child` points at `parent`: PostgreSQL refuses, and nothing is emptied.
    post(
        &app,
        &session,
        &truncations,
        &page,
        json!({ "tables": ["parent"], "confirm": "parent" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    assert_eq!(rows("parent").await, 1);

    post(
        &app,
        &session,
        &truncations,
        &page,
        json!({ "tables": ["parent"], "confirm": "parent", "cascade": true, "restart_identity": true }),
    )
    .await
    .assert_redirect_to(&page);
    assert_eq!((rows("parent").await, rows("child").await), (0, 0));

    let next: i32 = conn
        .query_one("INSERT INTO s.parent DEFAULT VALUES RETURNING id", &[])
        .await
        .unwrap()
        .get(0);

    assert_eq!(next, 1, "RESTART IDENTITY starts the sequence over");

    // Several tables are confirmed with a word, not a name. Emptying `child` is fine: it only points at `parent`.
    conn.batch_execute("INSERT INTO s.child (parent_id) VALUES (1)")
        .await
        .unwrap();

    post(
        &app,
        &session,
        &truncations,
        &page,
        json!({ "tables": ["loose", "child"], "confirm": "loose" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    post(
        &app,
        &session,
        &truncations,
        &page,
        json!({ "tables": ["loose", "child"], "confirm": "vaciar" }),
    )
    .await
    .assert_redirect_to(&page);
    assert_eq!(
        (rows("loose").await, rows("child").await, rows("parent").await),
        (0, 0, 1)
    );

    // A view isn't a table.
    post(
        &app,
        &session,
        &truncations,
        &page,
        json!({ "tables": ["v"], "confirm": "v" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);

    let relations = format!("{page}/relations");
    let both = json!([{ "kind": "views", "name": "v" }, { "kind": "tables", "name": "loose" }]);

    delete(
        &app,
        &session,
        &relations,
        &page,
        json!({ "objects": both, "confirm": "borrar" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    delete(
        &app,
        &session,
        &relations,
        &page,
        json!({ "objects": [], "confirm": "eliminar" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    delete(
        &app,
        &session,
        &relations,
        &page,
        json!({ "objects": [{ "kind": "functions", "name": "f" }], "confirm": "f" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);

    // `parent` is referenced by `child`, so it stays unless the drop cascades; and `loose` stays with it.
    delete(
        &app,
        &session,
        &relations,
        &page,
        json!({ "objects": [{ "kind": "tables", "name": "parent" }, { "kind": "tables", "name": "loose" }], "confirm": "eliminar" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    assert_eq!(rows("loose").await, 0, "a refused drop leaves the table in place");

    delete(
        &app,
        &session,
        &relations,
        &page,
        json!({ "objects": both, "confirm": "eliminar" }),
    )
    .await
    .assert_redirect_to(&page);

    let left = conn
        .query("SELECT relname::text FROM pg_class WHERE relnamespace = 's'::regnamespace AND relkind IN ('r', 'v') ORDER BY 1", &[])
        .await
        .unwrap();

    assert_eq!(
        left.iter().map(|row| row.get::<_, String>(0)).collect::<Vec<_>>(),
        ["child", "parent"]
    );

    delete(
        &app,
        &session,
        &relations,
        &page,
        json!({ "objects": [{ "kind": "tables", "name": "parent" }], "confirm": "parent", "cascade": true }),
    )
    .await
    .assert_redirect_to(&page);

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn the_create_script_covers_the_chosen_objects_or_the_whole_schema(app: Application) {
    let scratch = Scratch::new("ddl").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;

    conn.batch_execute(
        "CREATE SCHEMA s;
         CREATE TABLE s.orders (id serial PRIMARY KEY, total numeric(10, 2) NOT NULL);
         CREATE VIEW s.big AS SELECT * FROM s.orders WHERE total > 100",
    )
    .await
    .unwrap();

    let ddl = format!("{}/schemas/s/ddl", scratch.page());
    let one = json_of(&app, &session, &format!("{ddl}?names=%5B%22orders%22%5D")).await;

    one.assert_ok();

    let script = one.json();
    let sql = script["sql"].as_str().unwrap();

    assert_eq!(script["count"], 2, "the table and the sequence its serial column owns");
    assert_eq!(script["truncated"], false);
    assert!(sql.contains("CREATE TABLE s.orders ("), "{sql}");
    assert!(sql.contains("CREATE SEQUENCE s.orders_id_seq"), "{sql}");
    assert!(!sql.contains("big"), "{sql}");

    let whole = json_of(&app, &session, &ddl).await.json();
    let sql = whole["sql"].as_str().unwrap();

    assert_eq!(whole["count"], 3, "the table, its sequence and the view");
    assert!(sql.find("CREATE SEQUENCE s.orders_id_seq").unwrap() < sql.find("CREATE TABLE s.orders (").unwrap());
    assert!(
        sql.find("CREATE TABLE s.orders (").unwrap() < sql.find("VIEW s.big").unwrap(),
        "{sql}"
    );

    // A name that isn't there is skipped; a list that isn't JSON is a bad request.
    assert_eq!(
        json_of(&app, &session, &format!("{ddl}?names=%5B%22ghost%22%5D"))
            .await
            .json()["count"],
        0
    );
    json_of(&app, &session, &format!("{ddl}?names=orders"))
        .await
        .assert_status(400);

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn privileges_are_listed_and_changed_by_those_who_may(app: Application) {
    let scratch = Scratch::new("grants").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let page = scratch.page();
    let privileges_page = format!("{page}/privileges");

    conn.batch_execute("CREATE SCHEMA s").await.unwrap();

    let listed = app.get(&privileges_page).with_cookies_from(&session).await;

    listed.assert_inertia().component("Databases/Privileges");

    let data = value_of(&listed, "privileges");

    assert_eq!(data["owner"], "postgres");
    assert_eq!(data["applicable"], json!(["CONNECT", "CREATE", "TEMPORARY"]));
    assert!(
        data["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["grantee"] == "public")
    );
    assert!(
        value_of(&listed, "roles")
            .as_array()
            .unwrap()
            .contains(&json!("app_user"))
    );

    put(
        &app,
        &session,
        &privileges_page,
        &privileges_page,
        json!({ "grantee": "app_user", "grants": [{ "privilege": "CREATE", "grant_option": true }] }),
    )
    .await
    .assert_redirect_to(&privileges_page);

    let after = privileges::list(&conn, Target::Database(&scratch.database))
        .await
        .unwrap()
        .unwrap();
    let entry = after.entries.iter().find(|entry| entry.grantee == "app_user").unwrap();

    assert_eq!(
        (entry.grants[0].privilege.as_str(), entry.grants[0].grant_option),
        ("CREATE", true)
    );

    put(
        &app,
        &session,
        &privileges_page,
        &privileges_page,
        json!({ "grantee": "app_user", "grants": [] }),
    )
    .await
    .assert_redirect_to(&privileges_page);

    let after = privileges::list(&conn, Target::Database(&scratch.database))
        .await
        .unwrap()
        .unwrap();

    assert!(after.entries.iter().all(|entry| entry.grantee != "app_user"));

    // A privilege that doesn't apply to the object is refused before it reaches the server.
    put(
        &app,
        &session,
        &privileges_page,
        &privileges_page,
        json!({ "grantee": "app_user", "grants": [{ "privilege": "SELECT" }] }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);

    // A role that doesn't own the database can't change what is granted on it, and PostgreSQL only warns.
    let plain = sign_in(&app, "app_user", "app_user").await;

    put(
        &app,
        &plain,
        &privileges_page,
        &privileges_page,
        json!({ "grantee": "app_user", "grants": [{ "privilege": "CREATE" }] }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);

    let schema_page = format!("{page}/schemas/s/privileges");
    let shown = app.get(&schema_page).with_cookies_from(&session).await;

    shown.assert_inertia().component("Schemas/Privileges");
    assert_eq!(value_of(&shown, "privileges")["applicable"], json!(["USAGE", "CREATE"]));

    put(
        &app,
        &session,
        &schema_page,
        &schema_page,
        json!({ "grantee": "public", "grants": [{ "privilege": "USAGE" }] }),
    )
    .await
    .assert_redirect_to(&schema_page);

    let granted = privileges::list(&conn, Target::Schema("s")).await.unwrap().unwrap();

    assert!(
        granted
            .entries
            .iter()
            .any(|entry| entry.grantee == "public" && entry.grants[0].privilege == "USAGE")
    );

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_database_is_commented_given_away_renamed_and_copied(app: Application) {
    let scratch = Scratch::new("ops").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let admin = admin().await;
    let page = scratch.page();
    let renamed = format!("{}_renamed", scratch.database);
    let copy = format!("{}_copy", scratch.database);

    let shown = app.get(format!("{page}/operations")).with_cookies_from(&session).await;

    shown.assert_inertia().component("Databases/Operations");
    assert_eq!(value_of(&shown, "current"), false);

    let own = app
        .get("/databases/postgres/operations")
        .with_cookies_from(&session)
        .await;

    assert_eq!(value_of(&own, "current"), true);

    put(
        &app,
        &session,
        &page,
        &format!("{page}/operations"),
        json!({ "name": scratch.database, "owner": "app_user", "comment": "Demostración" }),
    )
    .await
    .assert_redirect_to(&page);

    let facts = databases::get(&admin, &scratch.database).await.unwrap().unwrap();

    assert_eq!(facts.owner, "app_user");
    assert_eq!(facts.comment.as_deref(), Some("Demostración"));

    // The session's own database can't be renamed, and the refusal leaves it alone.
    put(
        &app,
        &session,
        "/databases/postgres",
        "/databases/postgres/operations",
        json!({ "name": "postgres_other", "owner": "postgres" }),
    )
    .await
    .assert_redirect_back_with_errors(&["name"]);
    assert!(exists(&admin, "postgres").await);

    let conn = scratch.connect().await;

    conn.batch_execute("CREATE TABLE kept (id int); INSERT INTO kept VALUES (7)")
        .await
        .unwrap();
    drop(conn);

    put(
        &app,
        &session,
        &page,
        &format!("{page}/operations"),
        json!({ "name": renamed, "owner": "app_user", "comment": "Demostración" }),
    )
    .await
    .assert_redirect_to(format!("/databases/{renamed}"));
    assert!(!exists(&admin, &scratch.database).await);
    assert!(exists(&admin, &renamed).await);

    // Looking at the database opens the session's own pool to it, which must not stand in the copy's way.
    app.get(format!("/databases/{renamed}"))
        .with_cookies_from(&session)
        .await
        .assert_ok();

    post(
        &app,
        &session,
        &format!("/databases/{renamed}/copies"),
        &format!("/databases/{renamed}/operations"),
        json!({ "name": copy }),
    )
    .await
    .assert_redirect_to(format!("/databases/{copy}"));

    let copied = connect(&params("postgres", "postgres").with_database(&copy))
        .await
        .unwrap();
    let value: i32 = copied.query_one("SELECT id FROM kept", &[]).await.unwrap().get(0);

    assert_eq!(value, 7, "the copy has the data");
    drop(copied);

    post(
        &app,
        &session,
        &format!("/databases/{renamed}/copies"),
        &format!("/databases/{renamed}/operations"),
        json!({ "name": copy }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);

    // Nobody but the owner or a superuser changes a database; the other role is refused by PostgreSQL.
    let plain = sign_in(&app, "app_user", "app_user").await;

    put(
        &app,
        &plain,
        "/databases/postgres",
        "/databases/postgres/operations",
        json!({ "name": "postgres", "owner": "postgres", "comment": "no" }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);

    put(
        &app,
        &session,
        "/databases/no_such_database",
        "/",
        json!({ "name": "x" }),
    )
    .await
    .assert_status(404);

    scratch.drop(&[&renamed, &copy]).await;
}
