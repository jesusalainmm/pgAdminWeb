//! The page of one table, view or sequence: its structure and its operations, against a real PostgreSQL server
//! (see `connections.rs`). Every test works in a database of its own, which it drops at the end.

mod common;

use laravel::testing::prelude::*;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Value, json};

use common::{Scratch, delete, post, put, sign_in, value_of};

const SCHEMA: &str = "
    CREATE SCHEMA shop;
    CREATE SCHEMA archive;
    CREATE TABLE shop.customers (id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY, email text NOT NULL UNIQUE);
    CREATE TABLE shop.orders (
        id serial PRIMARY KEY,
        customer_id int NOT NULL REFERENCES shop.customers (id),
        net numeric(10,2) NOT NULL CHECK (net >= 0)
    );
    CREATE INDEX orders_by_customer ON shop.orders (customer_id) WHERE net > 0;
    CREATE VIEW shop.big_orders AS SELECT id, net FROM shop.orders WHERE net > 100;
    CREATE SEQUENCE shop.tickets;
    INSERT INTO shop.customers (email) VALUES ('a@example.com');
    INSERT INTO shop.orders (customer_id, net) VALUES (1, 150), (1, 20);";

#[laravel::test]
async fn the_table_pages_are_for_signed_in_users_only(app: Application) {
    for path in [
        "/databases/postgres/schemas/public/tables/x",
        "/databases/postgres/schemas/public/tables/x/operations",
        "/databases/postgres/schemas/public/tables/x/search",
    ] {
        app.get(path).await.assert_redirect_to("/login");
    }

    app.put("/databases/postgres/schemas/public/tables/x")
        .json(json!({ "name": "y" }))
        .await
        .assert_redirect_to("/login");
    app.delete("/databases/postgres/schemas/public/tables/x")
        .json(json!({ "confirm": "x" }))
        .await
        .assert_redirect_to("/login");
    app.get("/databases/postgres/schemas/public/tables/x/rows")
        .await
        .assert_redirect_to("/login");
    app.delete("/databases/postgres/schemas/public/tables/x/rows")
        .json(json!({ "rows": [] }))
        .await
        .assert_redirect_to("/login");
    app.post("/databases/postgres/schemas/public/tables/x/maintenance")
        .json(json!({ "task": "analyze" }))
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn the_structure_page_describes_the_relation_and_only_under_its_own_kind(app: Application) {
    let scratch = Scratch::new("table_page").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());

    conn.batch_execute(SCHEMA).await.unwrap();

    let page = app
        .get(format!("{base}/tables/orders"))
        .with_cookies_from(&session)
        .await;

    page.assert_inertia().component("Relations/Show");

    assert_eq!(value_of(&page, "nav")["object"], "orders");
    assert_eq!(value_of(&page, "relation")["kind"], "tables");

    let structure = value_of(&page, "structure");
    let columns: Vec<&str> = structure["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|column| column["name"].as_str().unwrap())
        .collect();
    let kinds: Vec<&str> = structure["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|constraint| constraint["kind"].as_str().unwrap())
        .collect();

    assert_eq!(columns, ["id", "customer_id", "net"]);
    assert_eq!(kinds, ["primary-key", "foreign", "check"]);
    assert_eq!(structure["indexes"].as_array().unwrap().len(), 2);
    assert_eq!(structure["constraints"][1]["references"]["table"], "customers");

    let referenced = app
        .get(format!("{base}/tables/customers"))
        .with_cookies_from(&session)
        .await;

    assert_eq!(value_of(&referenced, "structure")["referencedBy"][0]["table"], "orders");

    let view = app
        .get(format!("{base}/views/big_orders"))
        .with_cookies_from(&session)
        .await;

    view.assert_inertia().component("Relations/Show");
    assert!(value_of(&view, "structure")["indexes"].as_array().unwrap().is_empty());

    let sequence = app
        .get(format!("{base}/sequences/tickets"))
        .with_cookies_from(&session)
        .await;

    // A `bigint` travels as text: a JavaScript number would round it.
    assert_eq!(value_of(&sequence, "structure")["sequence"]["increment"], "1");

    // The kind in the address has to be the object's own, and the object has to exist.
    for path in [
        format!("{base}/views/orders"),
        format!("{base}/tables/big_orders"),
        format!("{base}/tables/nope"),
        format!("{}/schemas/nope/tables/orders", scratch.page()),
        format!("{base}/functions/orders"),
        format!("{base}/tables/orders/operations/extra"),
    ] {
        app.get(&path).with_cookies_from(&session).await.assert_status(404);
    }

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn the_operations_page_offers_owners_schemas_and_clusterable_indexes(app: Application) {
    let scratch = Scratch::new("table_ops_page").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());

    conn.batch_execute(SCHEMA).await.unwrap();

    let page = app
        .get(format!("{base}/tables/orders/operations"))
        .with_cookies_from(&session)
        .await;

    page.assert_inertia().component("Relations/Operations");

    assert!(
        value_of(&page, "owners")
            .as_array()
            .unwrap()
            .contains(&json!("app_user"))
    );
    assert_eq!(value_of(&page, "schemas"), json!(["archive", "public", "shop"]));
    assert_eq!(value_of(&page, "indexes"), json!(["orders_pkey"]));

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_relation_is_renamed_moved_commented_and_given_away_all_or_nothing(app: Application) {
    let scratch = Scratch::new("table_update").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());
    let page = format!("{base}/tables/orders/operations");
    conn.batch_execute(SCHEMA).await.unwrap();

    let place = async |name: &str| -> Option<(String, String, Option<String>)> {
        conn.query_opt(
            "SELECT n.nspname::text, pg_get_userbyid(c.relowner)::text, obj_description(c.oid, 'pg_class')
               FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE c.relname = $1",
            &[&name],
        )
        .await
        .unwrap()
        .map(|row| (row.get(0), row.get(1), row.get(2)))
    };

    // A refusal halfway undoes the rest: the schema doesn't exist, so the new name and comment don't stay.
    put(
        &app,
        &session,
        &format!("{base}/tables/orders"),
        &page,
        json!({ "name": "sales", "schema": "nowhere", "comment": "never" }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);
    assert_eq!(place("orders").await, Some(("shop".into(), "postgres".into(), None)));
    assert_eq!(place("sales").await, None);

    put(
        &app,
        &session,
        &format!("{base}/tables/orders"),
        &page,
        json!({ "name": "customers" }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);

    put(
        &app,
        &session,
        &format!("{base}/tables/orders"),
        &page,
        json!({ "name": "sales", "schema": "archive", "owner": "app_user", "comment": "it's all" }),
    )
    .await
    .assert_redirect_to(format!("{}/schemas/archive/tables/sales/operations", scratch.page()));

    assert_eq!(
        place("sales").await,
        Some(("archive".into(), "app_user".into(), Some("it's all".into())))
    );
    assert_eq!(place("orders").await, None);

    // A blank comment removes it; nothing else moves.
    let moved = format!("{}/schemas/archive/tables/sales", scratch.page());

    put(
        &app,
        &session,
        &moved,
        &format!("{moved}/operations"),
        json!({ "name": "sales", "schema": "archive", "owner": "app_user", "comment": "  " }),
    )
    .await
    .assert_redirect_to(format!("{moved}/operations"));
    assert_eq!(place("sales").await, Some(("archive".into(), "app_user".into(), None)));

    // Every kind has its own `ALTER`.
    put(
        &app,
        &session,
        &format!("{base}/views/big_orders"),
        &format!("{base}/views/big_orders/operations"),
        json!({ "name": "large", "schema": "shop" }),
    )
    .await
    .assert_redirect_to(format!("{base}/views/large/operations"));
    put(
        &app,
        &session,
        &format!("{base}/sequences/tickets"),
        &format!("{base}/sequences/tickets/operations"),
        json!({ "name": "passes", "schema": "shop" }),
    )
    .await
    .assert_redirect_to(format!("{base}/sequences/passes/operations"));

    put(
        &app,
        &session,
        &format!("{base}/tables/customers"),
        &format!("{base}/tables/customers/operations"),
        json!({ "name": "" }),
    )
    .await
    .assert_redirect_back_with_errors(&["name"]);

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn maintenance_commands_run_and_the_ones_that_do_not_apply_are_refused(app: Application) {
    let scratch = Scratch::new("table_maintenance").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());
    let page = format!("{base}/tables/orders/operations");
    let path = format!("{base}/tables/orders/maintenance");

    conn.batch_execute(SCHEMA).await.unwrap();

    for body in [
        json!({ "task": "vacuum" }),
        json!({ "task": "vacuum", "full": true, "freeze": true, "analyze": true }),
        json!({ "task": "analyze" }),
        json!({ "task": "reindex" }),
        json!({ "task": "reindex", "concurrently": true }),
        json!({ "task": "cluster", "index": "orders_pkey" }),
    ] {
        post(&app, &session, &path, &page, body.clone())
            .await
            .assert_redirect_to(&page);
    }

    let clustered: bool = conn
        .query_one(
            "SELECT indisclustered FROM pg_index WHERE indexrelid = 'shop.orders_pkey'::regclass",
            &[],
        )
        .await
        .unwrap()
        .get(0);

    assert!(clustered);

    post(&app, &session, &path, &page, json!({ "task": "defragment" }))
        .await
        .assert_redirect_back_with_errors(&["task"]);
    post(&app, &session, &path, &page, json!({ "task": "cluster" }))
        .await
        .assert_redirect_back_with_errors(&["index"]);
    post(
        &app,
        &session,
        &path,
        &page,
        json!({ "task": "cluster", "index": "nope" }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);
    post(
        &app,
        &session,
        &path,
        &page,
        json!({ "task": "cluster", "index": "orders_by_customer" }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);

    // A view has nothing to vacuum.
    post(
        &app,
        &session,
        &format!("{base}/views/big_orders/maintenance"),
        &format!("{base}/views/big_orders/operations"),
        json!({ "task": "analyze" }),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_relation_is_dropped_only_after_typing_its_name(app: Application) {
    let scratch = Scratch::new("table_drop").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());

    conn.batch_execute(SCHEMA).await.unwrap();

    let there = async |name: &str| -> bool {
        conn.query_one(
            "SELECT EXISTS (SELECT 1 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
                             WHERE n.nspname = 'shop' AND c.relname = $1)",
            &[&name],
        )
        .await
        .unwrap()
        .get(0)
    };
    let orders = format!("{base}/tables/orders");
    let operations = format!("{orders}/operations");

    delete(&app, &session, &orders, &operations, json!({ "confirm": "order" }))
        .await
        .assert_redirect_back_with_errors(&["confirm"]);
    assert!(there("orders").await);

    // `big_orders` reads `orders`: PostgreSQL refuses until CASCADE.
    delete(&app, &session, &orders, &operations, json!({ "confirm": "orders" }))
        .await
        .assert_redirect_back_with_errors(&["confirm"]);
    assert!(there("orders").await && there("big_orders").await);

    delete(
        &app,
        &session,
        &orders,
        &operations,
        json!({ "confirm": "orders", "cascade": true }),
    )
    .await
    .assert_redirect_to(format!("{}/schemas/shop", scratch.page()));
    assert!(!there("orders").await && !there("big_orders").await);
    assert!(there("customers").await);

    // The kind has to be the object's own: a table can't be dropped through `/views/`.
    delete(
        &app,
        &session,
        &format!("{base}/views/customers"),
        &operations,
        json!({ "confirm": "customers" }),
    )
    .await
    .assert_status(404);
    assert!(there("customers").await);

    drop(conn);
    scratch.drop(&[]).await;
}

fn query(path: &str, params: &[(&str, Value)]) -> String {
    let parts: Vec<String> = params
        .iter()
        .map(|(name, value)| {
            let text = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };

            format!("{name}={}", utf8_percent_encode(&text, NON_ALPHANUMERIC))
        })
        .collect();

    format!("{path}?{}", parts.join("&"))
}

fn ids(page: &laravel::testing::TestResponse) -> Vec<String> {
    value_of(page, "rows")["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row[0].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test]
async fn the_rows_page_lists_sorts_filters_and_pages(app: Application) {
    let scratch = Scratch::new("rows_page").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());
    let path = format!("{base}/tables/orders/rows");

    conn.batch_execute(SCHEMA).await.unwrap();
    conn.batch_execute("INSERT INTO shop.orders (customer_id, net) SELECT 1, g FROM generate_series(1, 5) g")
        .await
        .unwrap();

    let page = app.get(&path).with_cookies_from(&session).await;

    page.assert_inertia().component("Relations/Browse");

    assert_eq!(ids(&page), ["1", "2", "3", "4", "5", "6", "7"]);
    assert_eq!(value_of(&page, "table")["key"], json!(["id"]));
    assert_eq!(value_of(&page, "table")["columns"][2]["dataType"], "numeric(10,2)");
    assert_eq!(value_of(&page, "table")["foreignKeys"][0]["table"], "customers");
    assert_eq!(value_of(&page, "rows")["total"], 7);
    assert_eq!(value_of(&page, "rows")["totalExact"], true);
    assert_eq!(
        value_of(&page, "rows")["rows"][0][2],
        "150.00",
        "numbers keep their scale"
    );
    assert_eq!(value_of(&page, "query")["page"], 1);
    assert_eq!(value_of(&page, "query")["size"], 50);
    assert!(value_of(&page, "error").is_null());

    let sorted = app
        .get(query(
            &path,
            &[
                ("sort", json!([{ "column": "net", "descending": true }])),
                ("size", json!(3)),
                ("page", json!(2)),
            ],
        ))
        .with_cookies_from(&session)
        .await;

    assert_eq!(ids(&sorted), ["6", "5", "4"]);
    assert_eq!(value_of(&sorted, "rows")["hasMore"], true);
    assert_eq!(value_of(&sorted, "rows")["offset"], 3);

    let filtered = app
        .get(query(
            &path,
            &[(
                "filter",
                json!([
                    { "column": "net", "operator": "gt", "value": "2" },
                    { "column": "net", "operator": "lt", "value": "100" },
                ]),
            )],
        ))
        .with_cookies_from(&session)
        .await;

    assert_eq!(ids(&filtered), ["2", "5", "6", "7"]);
    assert_eq!(value_of(&filtered, "query")["filter"][0]["operator"], "gt");
    assert!(
        value_of(&filtered, "rows")["sql"]
            .as_str()
            .unwrap()
            .contains("WHERE \"net\" > '2' AND \"net\" < '100'")
    );

    // A page past the end, as after deleting the last rows, falls back to the last page. The size is capped.
    let past = app
        .get(query(&path, &[("size", json!(3)), ("page", json!(40))]))
        .with_cookies_from(&session)
        .await;

    assert_eq!(ids(&past), ["7"]);
    assert_eq!(value_of(&past, "query")["page"], 3);

    let huge = app
        .get(query(&path, &[("size", json!(100000))]))
        .with_cookies_from(&session)
        .await;

    assert_eq!(value_of(&huge, "query")["size"], 500);

    // Views and foreign keys read the same; a row of the view is not deletable.
    let view = app
        .get(format!("{base}/views/big_orders/rows"))
        .with_cookies_from(&session)
        .await;

    assert_eq!(ids(&view), ["1"]);
    assert_eq!(value_of(&view, "table")["key"], json!([]));

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn what_the_rows_page_cannot_read_is_said_on_the_page_and_the_address_is_checked(app: Application) {
    let scratch = Scratch::new("rows_errors").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());
    let path = format!("{base}/tables/orders/rows");

    conn.batch_execute(SCHEMA).await.unwrap();

    // The page still renders, with the columns to fix the filter, and PostgreSQL's complaint in Spanish.
    for (condition, says) in [
        (json!({ "column": "net", "operator": "eq", "value": "lots" }), "formato"),
        (json!({ "column": "nope", "operator": "eq", "value": "1" }), "nope"),
    ] {
        let page = app
            .get(query(&path, &[("filter", json!([condition]))]))
            .with_cookies_from(&session)
            .await;

        page.assert_inertia().component("Relations/Browse");

        assert!(value_of(&page, "rows").is_null());
        assert!(value_of(&page, "error").as_str().unwrap().contains(says), "{page:?}");
        assert_eq!(value_of(&page, "table")["columns"].as_array().unwrap().len(), 3);
    }

    // What the page never writes is a bad request; a sequence or a wrong kind is not found.
    app.get(query(&path, &[("filter", json!("not json"))]))
        .with_cookies_from(&session)
        .await
        .assert_status(400);
    app.get(query(&path, &[("sort", json!({ "column": "net" }))]))
        .with_cookies_from(&session)
        .await
        .assert_status(400);

    for path in [
        format!("{base}/sequences/tickets/rows"),
        format!("{base}/views/orders/rows"),
        format!("{base}/tables/nope/rows"),
    ] {
        app.get(path).with_cookies_from(&session).await.assert_status(404);
    }

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn rows_are_deleted_by_their_key_and_only_where_there_is_one(app: Application) {
    let scratch = Scratch::new("rows_delete").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());
    let path = format!("{base}/tables/orders/rows");

    conn.batch_execute(SCHEMA).await.unwrap();
    conn.batch_execute(
        "CREATE TABLE shop.loose (a int); INSERT INTO shop.loose VALUES (1);
         INSERT INTO shop.orders (customer_id, net) VALUES (1, 1), (1, 2)",
    )
    .await
    .unwrap();

    let count = async |table: &str| -> i64 {
        conn.query_one(&format!("SELECT count(*) FROM shop.{table}"), &[])
            .await
            .unwrap()
            .get(0)
    };

    // Nothing is deleted when any key is refused, and nothing is when none was given.
    for rows in [json!([["1"], ["abc"]]), json!([]), json!([["1", "extra"]]), json!([[]])] {
        delete(&app, &session, &path, &path, json!({ "rows": rows.to_string() }))
            .await
            .assert_redirect_back_with_errors(&["confirm"]);
    }

    assert_eq!(count("orders").await, 4);

    delete(
        &app,
        &session,
        &path,
        &path,
        json!({ "rows": json!([["1"], ["3"], ["999"]]).to_string() }),
    )
    .await
    .assert_redirect_to(path.clone());

    assert_eq!(count("orders").await, 2);

    // A table with no key, and a view, are read-only.
    for (target, body) in [
        (
            format!("{base}/tables/loose/rows"),
            json!({ "rows": json!([["1"]]).to_string() }),
        ),
        (
            format!("{base}/views/big_orders/rows"),
            json!({ "rows": json!([["1"]]).to_string() }),
        ),
    ] {
        delete(&app, &session, &target, &target, body)
            .await
            .assert_redirect_back_with_errors(&["confirm"]);
    }

    assert_eq!(count("loose").await, 1);

    // Rows that others point at stay, and PostgreSQL says why.
    let customers = format!("{base}/tables/customers/rows");

    delete(
        &app,
        &session,
        &customers,
        &customers,
        json!({ "rows": json!([["1"]]).to_string() }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    assert_eq!(count("customers").await, 1);

    drop(conn);
    scratch.drop(&[]).await;
}

fn cell(column: &str, mode: &str, value: &str) -> Value {
    json!({ "column": column, "mode": mode, "value": value })
}

fn text(column: &str, value: &str) -> Value {
    cell(column, "text", value)
}

/// The body a form of a row sends: the whole of it as one JSON text, so the framework can't trim what was typed.
fn row_form(values: &[Value], key: &[&str], again: bool) -> Value {
    json!({ "payload": json!({ "key": key, "values": values, "again": again }).to_string() })
}

fn shown(path: &str, key: &str) -> String {
    query(
        path,
        &[("filter", json!([{ "column": "id", "operator": "eq", "value": key }]))],
    )
}

#[laravel::test]
async fn the_forms_of_a_row_are_for_signed_in_users_only(app: Application) {
    let path = "/databases/postgres/schemas/public/tables/x/rows";

    for target in [format!("{path}/create"), format!("{path}/edit")] {
        app.get(target).await.assert_redirect_to("/login");
    }

    app.post(path)
        .json(row_form(&[], &[], false))
        .await
        .assert_redirect_to("/login");
    app.put(path)
        .json(row_form(&[], &[], false))
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn a_row_is_inserted_exactly_as_typed_and_shown_afterwards(app: Application) {
    let scratch = Scratch::new("rows_insert").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());
    let path = format!("{base}/tables/notes/rows");

    conn.batch_execute(SCHEMA).await.unwrap();
    conn.batch_execute(
        "CREATE TABLE shop.notes (id serial PRIMARY KEY, title text NOT NULL, body text, score int DEFAULT 5);
         CREATE TABLE shop.loose (a int);",
    )
    .await
    .unwrap();

    // The form asks for the table's columns, with what fills each one.
    let form = app.get(format!("{path}/create")).with_cookies_from(&session).await;

    form.assert_inertia().component("Relations/Insert");

    assert_eq!(value_of(&form, "table")["writable"], true);
    assert_eq!(
        value_of(&form, "table")["columns"][0]["default"],
        "nextval('shop.notes_id_seq'::regclass)"
    );
    assert_eq!(value_of(&form, "table")["columns"][3]["default"], "5");
    assert!(value_of(&form, "row").is_null());

    // What is typed is kept to the space, and an empty text is a value, not a NULL.
    post(
        &app,
        &session,
        &path,
        &path,
        row_form(
            &[
                text("title", "  padded \n"),
                text("body", ""),
                cell("score", "default", ""),
            ],
            &[],
            false,
        ),
    )
    .await
    .assert_redirect_to(shown(&path, "1"));

    let stored = conn
        .query_one("SELECT title, body, score FROM shop.notes WHERE id = 1", &[])
        .await
        .unwrap();

    assert_eq!(stored.get::<_, String>(0), "  padded \n");
    assert_eq!(stored.get::<_, Option<String>>(1), Some(String::new()));
    assert_eq!(stored.get::<_, i32>(2), 5);

    // NULL, and saving to type the next one.
    post(
        &app,
        &session,
        &path,
        &path,
        row_form(
            &[text("title", "second"), cell("body", "null", ""), text("score", "9")],
            &[],
            true,
        ),
    )
    .await
    .assert_redirect_to(format!("{path}/create"));

    let second = conn
        .query_one("SELECT body, score FROM shop.notes WHERE id = 2", &[])
        .await
        .unwrap();

    assert_eq!(second.get::<_, Option<String>>(0), None);
    assert_eq!(second.get::<_, i32>(1), 9);

    // A table with no key takes rows too, and goes back to all of its rows.
    let loose = format!("{base}/tables/loose/rows");

    post(&app, &session, &loose, &loose, row_form(&[text("a", "3")], &[], false))
        .await
        .assert_redirect_to(loose.clone());

    // PostgreSQL's refusals come back to the form and write nothing.
    for values in [
        vec![cell("title", "null", "")],
        vec![text("title", "x"), text("score", "many")],
        vec![text("title", "x"), text("nope", "1")],
    ] {
        post(&app, &session, &path, &path, row_form(&values, &[], false))
            .await
            .assert_redirect_back_with_errors(&["form"]);
    }

    let count: i64 = conn
        .query_one("SELECT count(*) FROM shop.notes", &[])
        .await
        .unwrap()
        .get(0);

    assert_eq!(count, 2);

    // A copy opens the form with the row's values; what isn't a row's is a 404, or a form that says why.
    let copy = app
        .get(query(&format!("{path}/create"), &[("copy", json!(["1"]))]))
        .with_cookies_from(&session)
        .await;

    copy.assert_inertia().component("Relations/Insert");

    assert_eq!(value_of(&copy, "row")["values"], json!(["1", "  padded \n", "", "5"]));

    app.get(query(&format!("{path}/create"), &[("copy", json!(["99"]))]))
        .with_cookies_from(&session)
        .await
        .assert_status(404);

    let keyless = app
        .get(query(&format!("{loose}/create"), &[("copy", json!(["1"]))]))
        .with_cookies_from(&session)
        .await;

    assert!(value_of(&keyless, "row").is_null());
    assert!(value_of(&keyless, "error").as_str().unwrap().contains("clave"));

    app.get(query(&format!("{path}/create"), &[("copy", json!("not json"))]))
        .with_cookies_from(&session)
        .await
        .assert_status(400);

    // Only tables take rows.
    for target in [
        format!("{base}/views/big_orders/rows"),
        format!("{base}/sequences/tickets/rows"),
    ] {
        app.get(format!("{target}/create"))
            .with_cookies_from(&session)
            .await
            .assert_status(404);
        post(&app, &session, &target, &target, row_form(&[], &[], false))
            .await
            .assert_status(404);
    }

    post(&app, &session, &path, &path, json!({ "payload": "not json" }))
        .await
        .assert_status(400);

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_row_is_changed_by_its_key_and_only_where_it_has_one(app: Application) {
    let scratch = Scratch::new("rows_update").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());
    let path = format!("{base}/tables/notes/rows");

    conn.batch_execute(SCHEMA).await.unwrap();
    conn.batch_execute(
        "CREATE TABLE shop.notes (id serial PRIMARY KEY, title text NOT NULL, body text);
         CREATE TABLE shop.loose (a int); INSERT INTO shop.loose VALUES (1);
         INSERT INTO shop.notes (title, body) VALUES ('one', 'first'), (' two ', NULL)",
    )
    .await
    .unwrap();

    let form = app
        .get(query(&format!("{path}/edit"), &[("key", json!(["2"]))]))
        .with_cookies_from(&session)
        .await;

    form.assert_inertia().component("Relations/Edit");

    assert_eq!(value_of(&form, "original"), json!(["2"]));
    assert_eq!(value_of(&form, "row")["values"], json!(["2", " two ", null]));
    assert_eq!(value_of(&form, "row")["tooLong"], json!([]));

    // Only the columns sent change, the key included; the page then shows the row under its new key.
    put(
        &app,
        &session,
        &path,
        &path,
        row_form(&[text("title", " 2 "), text("id", "20")], &["2"], false),
    )
    .await
    .assert_redirect_to(shown(&path, "20"));

    let rows = conn
        .query("SELECT id, title, body FROM shop.notes ORDER BY id", &[])
        .await
        .unwrap();

    assert_eq!(rows[0].get::<_, String>(1), "one");
    assert_eq!(rows[1].get::<_, i32>(0), 20);
    assert_eq!(rows[1].get::<_, String>(1), " 2 ");

    // A cell changed in place stays on the page of rows it came from, with its filter, and says why it was refused.
    let listing = shown(&path, "1");
    let in_place =
        |value: Value| json!({ "payload": json!({ "key": ["1"], "values": [value], "stay": true }).to_string() });

    put(&app, &session, &path, &listing, in_place(text("title", "uno")))
        .await
        .assert_redirect_back_without_errors();
    put(&app, &session, &path, &listing, in_place(cell("title", "null", "")))
        .await
        .assert_redirect_back_with_errors(&["form"]);

    assert_eq!(
        conn.query_one("SELECT title FROM shop.notes WHERE id = 1", &[])
            .await
            .unwrap()
            .get::<_, String>(0),
        "uno"
    );
    conn.batch_execute("UPDATE shop.notes SET title = 'one' WHERE id = 1")
        .await
        .unwrap();

    // Refused: the form shows why, and nothing changed. A row that went away says so.
    for (values, key) in [
        (vec![cell("title", "null", "")], "1"),
        (vec![text("id", "20")], "1"),
        (vec![], "1"),
        (vec![text("title", "x")], "999"),
        (vec![text("title", "x")], "1\u{0}"),
    ] {
        put(&app, &session, &path, &path, row_form(&values, &[key], false))
            .await
            .assert_redirect_back_with_errors(&["form"]);
    }

    assert_eq!(
        conn.query_one("SELECT title FROM shop.notes WHERE id = 1", &[])
            .await
            .unwrap()
            .get::<_, String>(0),
        "one"
    );

    // A table with no key can't be changed; an address with no key, or with a row that isn't there, is a 404.
    let loose = format!("{base}/tables/loose/rows");

    put(
        &app,
        &session,
        &loose,
        &loose,
        row_form(&[text("a", "2")], &["1"], false),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);

    for target in [
        query(&format!("{loose}/edit"), &[("key", json!(["1"]))]),
        query(&format!("{path}/edit"), &[("key", json!(["999"]))]),
        format!("{path}/edit"),
        query(&format!("{base}/views/big_orders/rows/edit"), &[("key", json!(["1"]))]),
    ] {
        app.get(target).with_cookies_from(&session).await.assert_status(404);
    }

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn the_search_page_knows_the_columns_of_tables_and_views_but_not_of_sequences(app: Application) {
    let scratch = Scratch::new("rows_search").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());

    conn.batch_execute(SCHEMA).await.unwrap();

    for (kind, name, columns) in [("tables", "orders", 3), ("views", "big_orders", 2)] {
        let page = app
            .get(format!("{base}/{kind}/{name}/search"))
            .with_cookies_from(&session)
            .await;

        page.assert_inertia().component("Relations/Search");

        assert_eq!(value_of(&page, "table")["columns"].as_array().unwrap().len(), columns);
        assert_eq!(value_of(&page, "nav")["object"], name);
    }

    for path in [
        format!("{base}/sequences/tickets/search"),
        format!("{base}/views/orders/search"),
        format!("{base}/tables/nope/search"),
    ] {
        app.get(path).with_cookies_from(&session).await.assert_status(404);
    }

    drop(conn);
    scratch.drop(&[]).await;
}
