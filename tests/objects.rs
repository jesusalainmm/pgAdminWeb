//! The pages of views, sequences, routines, types, triggers, row security, partitions, replication and foreign
//! data, against a real PostgreSQL server (see `connections.rs`). Every test works in a database of its own.

mod common;

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use pg_engine::Client;
use serde_json::json;

use common::{Scratch, delete, post, put, sign_in, value_of};

const ITEMS: &str = "
    CREATE TABLE items (id int PRIMARY KEY, label text NOT NULL);
    INSERT INTO items VALUES (1, 'a'), (2, 'b');";

async fn text(conn: &Client, sql: &str) -> String {
    conn.query_one(sql, &[])
        .await
        .unwrap_or_else(|error| panic!("{sql}\n{error:?}"))
        .get(0)
}

/// The number the address names an object by.
async fn oid(conn: &Client, object: &str) -> i64 {
    conn.query_one(&format!("SELECT {object}::oid::int8"), &[])
        .await
        .unwrap()
        .get(0)
}

async fn open(app: &Application, session: &TestResponse, path: &str) -> TestResponse {
    app.get(path).with_cookies_from(session).await
}

#[laravel::test]
async fn the_object_pages_are_for_signed_in_users_only(app: Application) {
    for path in [
        "/databases/postgres/routines",
        "/databases/postgres/types",
        "/databases/postgres/replication",
        "/databases/postgres/foreign",
    ] {
        app.get(path).await.assert_redirect_to("/login");
    }

    app.post("/databases/postgres/routines")
        .json(json!({ "definition": "x" }))
        .await
        .assert_redirect_to("/login");
    app.post("/databases/postgres/subscriptions")
        .json(json!({ "payload": "{}" }))
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn a_view_is_created_and_rewritten_and_a_materialized_one_refreshed(app: Application) {
    let scratch = Scratch::new("views").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    conn.batch_execute(ITEMS).await.unwrap();

    let schema = format!("{}/schemas/public", scratch.page());
    let views = format!("{schema}/views");

    post(
        &app,
        &session,
        &views,
        &schema,
        json!({ "name": "few", "query": "SELECT 1; DROP TABLE items" }),
    )
    .await
    .assert_redirect_back_with_errors(&["query"]);

    let view = format!("{schema}/views/few");

    post(
        &app,
        &session,
        &views,
        &schema,
        json!({ "name": "few", "query": "SELECT id FROM items WHERE id < 2;" }),
    )
    .await
    .assert_redirect_to(&view);

    let page = open(&app, &session, &view).await;

    assert!(
        value_of(&page, "view")["definition"]
            .as_str()
            .unwrap()
            .contains("items")
    );

    put(
        &app,
        &session,
        &format!("{view}/definition"),
        &view,
        json!({ "query": "SELECT id, label FROM items" }),
    )
    .await
    .assert_redirect_to(&view);
    assert_eq!(text(&conn, "SELECT count(label)::text FROM few").await, "2");

    // Only a materialized view keeps rows to refresh.
    post(
        &app,
        &session,
        &format!("{view}/refreshes"),
        &view,
        json!({ "with_data": true }),
    )
    .await
    .assert_status(404);

    let kept = format!("{schema}/materialized-views/kept");

    post(
        &app,
        &session,
        &views,
        &schema,
        json!({ "name": "kept", "query": "SELECT id FROM items", "materialized": true, "with_data": false }),
    )
    .await
    .assert_redirect_to(&kept);
    assert_eq!(value_of(&open(&app, &session, &kept).await, "view")["populated"], false);

    let refreshes = format!("{kept}/refreshes");

    post(&app, &session, &refreshes, &kept, json!({ "with_data": true }))
        .await
        .assert_redirect_to(&kept);
    assert_eq!(value_of(&open(&app, &session, &kept).await, "view")["populated"], true);

    // Concurrently needs a unique index.
    post(
        &app,
        &session,
        &refreshes,
        &kept,
        json!({ "with_data": true, "concurrently": true }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_sequence_keeps_bigint_values_exact(app: Application) {
    let scratch = Scratch::new("sequences").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let schema = format!("{}/schemas/public", scratch.page());
    let sequences = format!("{schema}/sequences");
    let sequence = format!("{sequences}/big");
    let settings = |increment: &str| {
        json!({
            "name": "big",
            "settings": {
                "data_type": "bigint", "start": "5", "max": "9223372036854775807", "increment": increment,
            },
        })
    };

    post(&app, &session, &sequences, &schema, settings("two"))
        .await
        .assert_redirect_back_with_errors(&["increment"]);
    post(&app, &session, &sequences, &schema, settings("2"))
        .await
        .assert_redirect_to(&sequence);

    let facts = value_of(&open(&app, &session, &sequence).await, "structure")["sequence"].clone();

    assert_eq!(facts["max"], "9223372036854775807");
    assert_eq!(facts["start"], "5");
    assert_eq!(facts["increment"], "2");

    put(
        &app,
        &session,
        &format!("{sequence}/sequence"),
        &sequence,
        json!({ "settings": { "cycle": true }, "restart": "100" }),
    )
    .await
    .assert_redirect_to(&sequence);
    assert_eq!(text(&conn, "SELECT nextval('big')::text").await, "100");

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_routine_is_written_called_renamed_and_dropped(app: Application) {
    let scratch = Scratch::new("routines").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let routines = format!("{}/routines", scratch.page());

    open(&app, &session, &format!("{routines}/create?kind=procedure"))
        .await
        .assert_inertia()
        .component("Routines/Show");
    post(
        &app,
        &session,
        &routines,
        &routines,
        json!({ "definition": "DROP SCHEMA public" }),
    )
    .await
    .assert_redirect_back_with_errors(&["definition"]);

    let written = post(
        &app,
        &session,
        &routines,
        &routines,
        json!({ "definition": "CREATE FUNCTION add_one(n int) RETURNS int LANGUAGE sql AS 'SELECT n + 1'" }),
    )
    .await;
    let routine = format!(
        "{routines}/{}",
        oid(&conn, "'public.add_one(integer)'::regprocedure").await
    );

    written.assert_redirect_to(&routine);

    let listed = value_of(&open(&app, &session, &routines).await, "routines");

    assert_eq!(listed["total"], 1);
    assert_eq!(listed["items"][0]["name"], "add_one");

    put(
        &app,
        &session,
        &format!("{routine}/definition"),
        &routine,
        json!({ "definition": "CREATE OR REPLACE FUNCTION add_one(n int) RETURNS int LANGUAGE sql AS 'SELECT n + 2'" }),
    )
    .await
    .assert_redirect_to(&routine);
    assert_eq!(text(&conn, "SELECT add_one(1)::text").await, "3");

    let call = open(&app, &session, &format!("{routine}/call")).await;

    call.assert_inertia().component("Sql/Editor");
    assert!(value_of(&call, "initial").as_str().unwrap().contains("add_one"));

    put(
        &app,
        &session,
        &routine,
        &routine,
        json!({ "name": "plus", "schema": "public", "owner": "postgres", "comment": "Suma" }),
    )
    .await
    .assert_redirect_to(&routine);
    assert_eq!(
        value_of(&open(&app, &session, &routine).await, "routine")["comment"],
        "Suma"
    );

    delete(&app, &session, &routine, &routine, json!({ "confirm": "add_one" }))
        .await
        .assert_redirect_back_with_errors(&["confirm"]);
    delete(&app, &session, &routine, &routine, json!({ "confirm": "plus" }))
        .await
        .assert_redirect_to(&routines);
    open(&app, &session, &routine).await.assert_status(404);

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn enums_composites_and_domains_are_managed(app: Application) {
    let scratch = Scratch::new("types").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let types = format!("{}/types", scratch.page());

    let created = post(
        &app,
        &session,
        &types,
        &types,
        json!({ "kind": "enum", "schema": "public", "name": "mood", "labels": ["sad", "happy"] }),
    )
    .await;
    let mood = format!("{types}/{}", oid(&conn, "'public.mood'::regtype").await);

    created.assert_redirect_to(&mood);

    let values = format!("{mood}/values");

    post(
        &app,
        &session,
        &values,
        &mood,
        json!({ "value": "ok", "before": "happy" }),
    )
    .await
    .assert_redirect_to(&mood);
    put(&app, &session, &values, &mood, json!({ "from": "sad", "to": "low" }))
        .await
        .assert_redirect_to(&mood);
    assert_eq!(
        text(&conn, "SELECT enum_range(NULL::mood)::text").await,
        "{low,ok,happy}"
    );

    conn.batch_execute("CREATE TABLE people (feels mood)").await.unwrap();
    delete(&app, &session, &mood, &mood, json!({ "confirm": "mood" }))
        .await
        .assert_redirect_back_with_errors(&["confirm"]);

    post(
        &app,
        &session,
        &types,
        &types,
        json!({
            "kind": "composite", "schema": "public", "name": "pair",
            "attributes": [{ "name": "x", "data_type": "int4" }],
        }),
    )
    .await;

    let pair = format!("{types}/{}", oid(&conn, "'public.pair'::regtype").await);
    let attributes = format!("{pair}/attributes");

    post(
        &app,
        &session,
        &attributes,
        &pair,
        json!({ "name": "y", "data_type": "numeric(10,2)" }),
    )
    .await
    .assert_redirect_to(&pair);
    delete(
        &app,
        &session,
        &attributes,
        &pair,
        json!({ "name": "y", "confirm": "no" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    delete(
        &app,
        &session,
        &attributes,
        &pair,
        json!({ "name": "y", "confirm": "y" }),
    )
    .await
    .assert_redirect_to(&pair);

    post(
        &app,
        &session,
        &types,
        &types,
        json!({ "kind": "domain", "schema": "public", "name": "positive", "base_type": "integer", "check": "VALUE > 0" }),
    )
    .await;

    let positive = format!("{types}/{}", oid(&conn, "'public.positive'::regtype").await);
    let constraints = format!("{positive}/domain/constraints");

    put(
        &app,
        &session,
        &format!("{positive}/domain"),
        &positive,
        json!({ "default": "1", "not_null": true }),
    )
    .await
    .assert_redirect_to(&positive);
    post(
        &app,
        &session,
        &constraints,
        &positive,
        json!({ "name": "small", "check": "VALUE < 100", "not_valid": true }),
    )
    .await
    .assert_redirect_to(&positive);
    put(&app, &session, &constraints, &positive, json!({ "name": "small" }))
        .await
        .assert_redirect_to(&positive);
    delete(
        &app,
        &session,
        &constraints,
        &positive,
        json!({ "name": "small", "confirm": "small" }),
    )
    .await
    .assert_redirect_to(&positive);

    let detail = value_of(&open(&app, &session, &positive).await, "data_type");

    assert_eq!(detail["domain"]["notNull"], true);
    assert_eq!(detail["domain"]["constraints"].as_array().unwrap().len(), 1);

    delete(&app, &session, &positive, &positive, json!({ "confirm": "positive" }))
        .await
        .assert_redirect_to(&types);
    open(&app, &session, &positive).await.assert_status(404);
    open(&app, &session, &format!("{types}/abc")).await.assert_status(404);

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn triggers_and_policies_of_a_table_are_managed(app: Application) {
    let scratch = Scratch::new("triggers").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    conn.batch_execute(ITEMS).await.unwrap();
    conn.batch_execute("CREATE FUNCTION noop() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RETURN NEW; END $$")
        .await
        .unwrap();

    let table = format!("{}/schemas/public/tables/items", scratch.page());
    let triggers = format!("{table}/triggers");
    let new_trigger = json!({
        "name": "keep", "timing": "before", "insert": true, "for_each_row": true,
        "function_schema": "public", "function_name": "noop", "arguments": r#"["", " x "]"#,
    });

    post(&app, &session, &triggers, &table, new_trigger)
        .await
        .assert_redirect_to(&table);
    assert!(
        text(
            &conn,
            "SELECT pg_get_triggerdef(oid) FROM pg_trigger WHERE tgname = 'keep'"
        )
        .await
        .contains("noop('', ' x ')")
    );

    let trigger = format!("{triggers}/keep");

    put(&app, &session, &trigger, &table, json!({ "state": "disabled" }))
        .await
        .assert_redirect_to(&table);

    let page = open(&app, &session, &table).await;

    assert_eq!(value_of(&page, "structure")["triggers"][0]["state"], "disabled");
    assert_eq!(value_of(&page, "trigger_functions")[0]["name"], "noop");

    put(
        &app,
        &session,
        &format!("{triggers}/nope"),
        &table,
        json!({ "state": "disabled" }),
    )
    .await
    .assert_status(404);
    delete(&app, &session, &trigger, &table, json!({ "confirm": "kee" }))
        .await
        .assert_redirect_back_with_errors(&["confirm"]);
    delete(&app, &session, &trigger, &table, json!({ "confirm": "keep" }))
        .await
        .assert_redirect_to(&table);

    put(
        &app,
        &session,
        &format!("{table}/security"),
        &table,
        json!({ "enabled": true, "forced": true }),
    )
    .await
    .assert_redirect_to(&table);
    post(
        &app,
        &session,
        &format!("{table}/policies"),
        &table,
        json!({ "name": "mine", "permissive": true, "command": "select", "roles": ["app_user"], "using": "id > 0" }),
    )
    .await
    .assert_redirect_to(&table);

    let security = value_of(&open(&app, &session, &table).await, "security");

    assert_eq!(security["enabled"], true);
    assert_eq!(security["forced"], true);
    assert_eq!(security["policies"][0]["command"], "select");
    assert_eq!(security["policies"][0]["roles"], json!(["app_user"]));

    put(
        &app,
        &session,
        &format!("{table}/policies/mine"),
        &table,
        json!({ "name": "ours", "roles": [], "using": "id > 1" }),
    )
    .await
    .assert_redirect_to(&table);
    delete(
        &app,
        &session,
        &format!("{table}/policies/ours"),
        &table,
        json!({ "confirm": "ours" }),
    )
    .await
    .assert_redirect_to(&table);
    assert_eq!(text(&conn, "SELECT count(*)::text FROM pg_policy").await, "0");

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn partitions_are_created_attached_and_detached(app: Application) {
    let scratch = Scratch::new("partitions").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let schema = format!("{}/schemas/public", scratch.page());
    let table = format!("{schema}/tables/events");

    post(
        &app,
        &session,
        &format!("{schema}/tables"),
        &schema,
        json!({
            "name": "events",
            "columns": [{ "name": "kind", "data_type": "text" }],
            "partition_strategy": "list",
            "partition_columns": ["kind"],
        }),
    )
    .await
    .assert_redirect_to(&table);

    let partitions = format!("{table}/partitions");
    let values = json!([{ "type": "value", "text": " spaced " }, { "type": "null" }]);
    let new = json!({ "schema": "public", "name": "events_x", "bound": { "type": "list", "values": values } });

    post(
        &app,
        &session,
        &partitions,
        &table,
        json!({ "payload": new.to_string() }),
    )
    .await
    .assert_redirect_to(&table);
    conn.batch_execute("CREATE TABLE loose (kind text)").await.unwrap();

    let attach = json!({ "attach": true, "schema": "public", "name": "loose", "bound": { "type": "default" } });

    post(
        &app,
        &session,
        &partitions,
        &table,
        json!({ "payload": attach.to_string() }),
    )
    .await
    .assert_redirect_to(&table);

    let listed = value_of(&open(&app, &session, &table).await, "partitioning");

    assert_eq!(listed["strategy"], "list");
    assert_eq!(listed["partitions"][0]["name"], "events_x");
    assert!(
        listed["partitions"][0]["bound"]
            .as_str()
            .unwrap()
            .contains("' spaced '"),
        "the value arrives as it was typed"
    );
    assert_eq!(listed["partitions"][1]["bound"], "DEFAULT");

    delete(
        &app,
        &session,
        &partitions,
        &table,
        json!({ "schema": "public", "name": "pg_class", "confirm": "pg_class" }),
    )
    .await
    .assert_status(404);
    delete(
        &app,
        &session,
        &partitions,
        &table,
        json!({ "schema": "public", "name": "loose", "confirm": "loose" }),
    )
    .await
    .assert_redirect_to(&table);
    assert_eq!(text(&conn, "SELECT count(*)::text FROM loose").await, "0");

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn replication_is_managed_and_the_password_never_comes_back(app: Application) {
    let scratch = Scratch::new("replication").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    conn.batch_execute(ITEMS).await.unwrap();

    let page = format!("{}/replication", scratch.page());
    let publications = format!("{}/publications", scratch.page());
    let subscriptions = format!("{}/subscriptions", scratch.page());

    post(
        &app,
        &session,
        &publications,
        &page,
        json!({ "name": "changes", "tables": [{ "schema": "public", "name": "items" }], "insert": true }),
    )
    .await
    .assert_redirect_to(&page);

    let shown = open(&app, &session, &page).await;

    shown.assert_inertia().component("Replication/Index");
    assert_eq!(value_of(&shown, "publications")[0]["tables"][0]["name"], "items");
    assert_eq!(value_of(&shown, "tables")[0]["name"], "items");

    let publication = format!("{publications}/changes");

    put(
        &app,
        &session,
        &publication,
        &page,
        json!({ "insert": true, "update": true }),
    )
    .await
    .assert_redirect_to(&page);
    delete(&app, &session, &publication, &page, json!({ "confirm": "change" }))
        .await
        .assert_redirect_back_with_errors(&["confirm"]);
    delete(&app, &session, &publication, &page, json!({ "confirm": "changes" }))
        .await
        .assert_redirect_to(&page);

    let new = json!({
        "name": "copy", "host": "elsewhere.invalid", "port": 5432, "dbname": "source", "user": "replica",
        "password": " not a real one ", "ssl_mode": "require", "publications": ["changes"], "connect": false,
    });

    post(
        &app,
        &session,
        &subscriptions,
        &page,
        json!({ "payload": new.to_string() }),
    )
    .await
    .assert_redirect_to(&page);
    // Stored exactly as typed, spaces included…
    assert!(
        text(&conn, "SELECT subconninfo FROM pg_subscription WHERE subname = 'copy'")
            .await
            .contains("password=' not a real one '")
    );

    // …and never sent back.
    let listed = value_of(&open(&app, &session, &page).await, "subscriptions");

    assert_eq!(listed[0]["name"], "copy");
    assert!(!listed.to_string().contains("not a real one"));

    let subscription = format!("{subscriptions}/copy");

    put(&app, &session, &subscription, &page, json!({ "action": "refresh" }))
        .await
        .assert_redirect_back_with_errors(&["action"]);
    delete(
        &app,
        &session,
        &subscription,
        &page,
        json!({ "confirm": "copy", "keep_slot": true }),
    )
    .await
    .assert_redirect_to(&page);
    assert_eq!(
        text(
            &conn,
            "SELECT count(*)::text FROM pg_subscription WHERE subname = 'copy'"
        )
        .await,
        "0"
    );

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_foreign_server_is_mapped_imported_and_dropped(app: Application) {
    let scratch = Scratch::new("foreign").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    conn.batch_execute(ITEMS).await.unwrap();
    conn.batch_execute("CREATE EXTENSION postgres_fdw; CREATE SCHEMA far")
        .await
        .unwrap();

    let page = format!("{}/foreign", scratch.page());
    let servers = format!("{}/foreign-servers", scratch.page());
    let server = format!("{servers}/loop");
    // The server reaches itself, at the port it listens on rather than the one mapped outside its container.
    let port = text(&conn, "SELECT current_setting('port')").await;
    let options = json!([
        { "name": "host", "value": "127.0.0.1" },
        { "name": "port", "value": port },
        { "name": "dbname", "value": scratch.database },
    ]);

    post(
        &app,
        &session,
        &servers,
        &page,
        json!({ "name": "loop", "wrapper": "postgres_fdw", "payload": options.to_string() }),
    )
    .await
    .assert_redirect_to(&page);

    let mappings = format!("{server}/mappings");
    let credentials = json!([{ "name": "user", "value": "postgres" }, { "name": "password", "value": "postgres" }]);

    post(
        &app,
        &session,
        &mappings,
        &page,
        json!({ "user": "public", "payload": credentials.to_string() }),
    )
    .await
    .assert_redirect_to(&page);
    post(
        &app,
        &session,
        &format!("{server}/imports"),
        &page,
        json!({ "remote": "public", "local": "far", "only": ["items"] }),
    )
    .await
    .assert_redirect_to(&page);
    assert_eq!(text(&conn, "SELECT count(*)::text FROM far.items").await, "2");

    let listed = value_of(&open(&app, &session, &page).await, "servers");
    let secret = listed[0]["mappings"][0]["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|option| option["name"] == "password")
        .unwrap();

    assert_eq!(listed[0]["tables"], 1);
    assert_eq!(secret["value"], json!(null));

    delete(&app, &session, &server, &page, json!({ "confirm": "loop" }))
        .await
        .assert_redirect_back_with_errors(&["confirm"]);
    delete(
        &app,
        &session,
        &mappings,
        &page,
        json!({ "user": "public", "confirm": "public" }),
    )
    .await
    .assert_redirect_to(&page);
    delete(
        &app,
        &session,
        &server,
        &page,
        json!({ "confirm": "loop", "cascade": true }),
    )
    .await
    .assert_redirect_to(&page);
    assert_eq!(text(&conn, "SELECT count(*)::text FROM pg_foreign_server").await, "0");

    scratch.drop(&[]).await;
}

#[laravel::test]
async fn postgres_decides_what_a_role_without_privileges_may_do(app: Application) {
    let scratch = Scratch::new("denied").await;
    let session = sign_in(&app, "app_user", "app_user").await;
    let replication = format!("{}/replication", scratch.page());
    let foreign = format!("{}/foreign", scratch.page());
    let types = format!("{}/types", scratch.page());

    open(&app, &session, &replication)
        .await
        .assert_inertia()
        .component("Replication/Index");
    open(&app, &session, &foreign)
        .await
        .assert_inertia()
        .component("Foreign/Index");

    post(
        &app,
        &session,
        &format!("{}/publications", scratch.page()),
        &replication,
        json!({ "name": "mine", "insert": true }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);
    post(
        &app,
        &session,
        &types,
        &types,
        json!({ "kind": "enum", "schema": "public", "name": "mood", "labels": ["a"] }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);

    scratch.drop(&[]).await;
}
