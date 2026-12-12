//! Changing the structure of a table from its page: columns, indexes and constraints, against a real PostgreSQL
//! server (see `connections.rs`). Every test works in a database of its own, which it drops at the end.

mod common;

use laravel::testing::prelude::*;
use serde_json::json;

use common::{Scratch, delete, post, put, sign_in, value_of};

const SCHEMA: &str = "
    CREATE SCHEMA shop;
    CREATE TABLE shop.customers (id int PRIMARY KEY, email text NOT NULL);
    CREATE TABLE shop.orders (id int, customer_id int, net numeric(10,2), note text);
    CREATE VIEW shop.big AS SELECT id FROM shop.orders;
    CREATE SEQUENCE shop.tickets;
    INSERT INTO shop.customers VALUES (1, 'a@example.com'), (2, 'b@example.com');
    INSERT INTO shop.orders VALUES (1, 1, 10.5, NULL), (2, 2, 20, 'x');";

#[laravel::test]
async fn the_structure_changes_are_for_signed_in_users_only(app: Application) {
    let base = "/databases/postgres/schemas/public/tables/x";

    for path in [
        format!("{base}/columns"),
        format!("{base}/indexes"),
        format!("{base}/constraints"),
    ] {
        app.post(&path).json(json!({})).await.assert_redirect_to("/login");
    }

    for path in [
        format!("{base}/columns/a"),
        format!("{base}/indexes/a"),
        format!("{base}/constraints/a"),
    ] {
        app.put(&path).json(json!({})).await.assert_redirect_to("/login");
        app.delete(&path).json(json!({})).await.assert_redirect_to("/login");
    }

    app.post(format!("{base}/constraints/a/validation"))
        .await
        .assert_redirect_to("/login");
    app.get(format!("{base}/columns")).await.assert_redirect_to("/login");
    app.post("/databases/postgres/schemas/public/tables")
        .json(json!({ "name": "x" }))
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn columns_are_listed_added_changed_and_dropped(app: Application) {
    let scratch = Scratch::new("design_columns").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());
    let orders = format!("{base}/tables/orders");
    let page = orders.clone();

    conn.batch_execute(SCHEMA).await.unwrap();

    let columns = async || -> Vec<(String, String, bool, Option<String>)> {
        conn.query(
            "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), a.attnotnull, pg_get_expr(d.adbin, d.adrelid)
               FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
              WHERE a.attrelid = 'shop.orders'::regclass AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum",
            &[],
        )
        .await
        .unwrap()
        .iter()
        .map(|row| (row.get(0), row.get(1), row.get(2), row.get(3)))
        .collect()
    };

    // What the foreign key dialog asks: the columns of a table, or of a view.
    let listed = app
        .get(format!("{base}/tables/customers/columns"))
        .with_cookies_from(&session)
        .await;

    listed.assert_status(200);
    assert_eq!(
        listed.json(),
        json!([{ "name": "id", "dataType": "integer" }, { "name": "email", "dataType": "text" }])
    );
    app.get(format!("{base}/views/big/columns"))
        .with_cookies_from(&session)
        .await
        .assert_status(200);
    app.get(format!("{base}/sequences/tickets/columns"))
        .with_cookies_from(&session)
        .await
        .assert_status(404);

    // Adding.
    post(
        &app,
        &session,
        &format!("{orders}/columns"),
        &page,
        json!({ "name": "state", "data_type": "varchar(20)", "not_null": true, "default": "'new'", "comment": "where it is" }),
    )
    .await
    .assert_redirect_back_without_errors();

    assert_eq!(
        columns().await[4],
        (
            "state".into(),
            "character varying(20)".into(),
            true,
            Some("'new'::character varying".into())
        )
    );

    for form in [
        json!({ "name": "late", "data_type": "nope" }),
        json!({ "name": "state", "data_type": "int" }),
        json!({ "name": "wrong", "data_type": "int", "default": "1; DROP TABLE shop.orders" }),
        json!({ "name": "both", "data_type": "int", "default": "1", "identity": "always" }),
    ] {
        post(&app, &session, &format!("{orders}/columns"), &page, form)
            .await
            .assert_redirect_back_with_errors(&["form"]);
    }

    post(
        &app,
        &session,
        &format!("{orders}/columns"),
        &page,
        json!({ "name": "", "data_type": "int" }),
    )
    .await
    .assert_redirect_back_with_errors(&["name"]);
    post(
        &app,
        &session,
        &format!("{orders}/columns"),
        &page,
        json!({ "name": "odd", "data_type": "int", "identity": "sometimes" }),
    )
    .await
    .assert_status(400);

    assert_eq!(columns().await.len(), 5, "every refusal left the table as it was");

    // Changing: what differs is applied together, and what is the same spelled another way is not a change.
    put(
        &app,
        &session,
        &format!("{orders}/columns/net"),
        &page,
        json!({ "name": "cents", "data_type": "integer", "using": "round(net * 100)::integer", "not_null": false, "default": "0", "comment": "in cents" }),
    )
    .await
    .assert_redirect_back_without_errors();

    assert_eq!(
        columns().await[2],
        ("cents".into(), "integer".into(), false, Some("0".into()))
    );

    let cents: Vec<i32> = conn
        .query("SELECT cents FROM shop.orders ORDER BY id", &[])
        .await
        .unwrap()
        .iter()
        .map(|row| row.get(0))
        .collect();

    assert_eq!(cents, [1050, 2000]);

    for form in [
        // Nothing differs: `int4` is `integer`.
        json!({ "name": "cents", "data_type": "int4", "not_null": false, "default": "0", "comment": "in cents" }),
        // A NULL is there, so NOT NULL is refused and the new name with it.
        json!({ "name": "remark", "data_type": "text", "not_null": true }),
    ] {
        let column = if form["name"] == "remark" { "note" } else { "cents" };

        put(&app, &session, &format!("{orders}/columns/{column}"), &page, form)
            .await
            .assert_redirect_back_with_errors(&["form"]);
    }

    assert_eq!(columns().await[3].0, "note");

    // An unknown type is said on the type's own field.
    put(
        &app,
        &session,
        &format!("{orders}/columns/cents"),
        &page,
        json!({ "name": "cents", "data_type": "nope" }),
    )
    .await
    .assert_redirect_back_with_errors(&["data_type"]);

    put(
        &app,
        &session,
        &format!("{orders}/columns/nope"),
        &page,
        json!({ "name": "x", "data_type": "int" }),
    )
    .await
    .assert_status(404);

    // Dropping needs the name, and what depends on the column needs `cascade`.
    delete(
        &app,
        &session,
        &format!("{orders}/columns/note"),
        &page,
        json!({ "confirm": "not" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    delete(
        &app,
        &session,
        &format!("{orders}/columns/id"),
        &page,
        json!({ "confirm": "id" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);

    assert!(
        columns().await.iter().any(|column| column.0 == "id"),
        "the view reads it"
    );

    delete(
        &app,
        &session,
        &format!("{orders}/columns/id"),
        &page,
        json!({ "confirm": "id", "cascade": true }),
    )
    .await
    .assert_redirect_back_without_errors();

    assert!(!columns().await.iter().any(|column| column.0 == "id"));

    // Only tables have columns to change here.
    for target in [format!("{base}/views/big"), format!("{base}/sequences/tickets")] {
        post(
            &app,
            &session,
            &format!("{target}/columns"),
            &target,
            json!({ "name": "x", "data_type": "int" }),
        )
        .await
        .assert_status(404);
    }

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn indexes_are_created_renamed_and_dropped_only_from_their_own_table(app: Application) {
    let scratch = Scratch::new("design_indexes").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());
    let orders = format!("{base}/tables/orders");

    conn.batch_execute(SCHEMA).await.unwrap();
    conn.batch_execute("CREATE INDEX customers_email ON shop.customers (email)")
        .await
        .unwrap();

    let definition = async |name: &str| -> Option<String> {
        conn.query_opt(
            "SELECT indexdef FROM pg_indexes WHERE schemaname = 'shop' AND indexname = $1",
            &[&name],
        )
        .await
        .unwrap()
        .map(|row| row.get(0))
    };

    post(
        &app,
        &session,
        &format!("{orders}/indexes"),
        &orders,
        json!({
            "name": "by customer",
            "method": "btree",
            "unique": false,
            "keys": [{ "column": "customer_id" }, { "column": "net", "descending": true, "nulls": "last" }],
            "include": ["note"],
            "predicate": "net > 0",
        }),
    )
    .await
    .assert_redirect_back_without_errors();

    let created = definition("by customer").await.unwrap();

    assert!(
        created.contains("(customer_id, net DESC NULLS LAST) INCLUDE (note) WHERE (net > (0)::numeric)")
            || created.contains("WHERE (net > 0"),
        "{created}"
    );

    // Concurrent, with an expression and no name.
    post(
        &app,
        &session,
        &format!("{orders}/indexes"),
        &orders,
        json!({ "method": "btree", "keys": [{ "expression": "lower(note)" }], "concurrently": true }),
    )
    .await
    .assert_redirect_back_without_errors();

    assert!(definition("orders_lower_idx").await.is_some());

    for form in [
        json!({ "method": "btree", "keys": [] }),
        json!({ "method": "btree", "keys": [{ "column": "nope" }] }),
        json!({ "method": "btree", "keys": [{}] }),
        json!({ "method": "teapot", "keys": [{ "column": "id" }] }),
        json!({ "method": "btree", "keys": [{ "column": "id", "expression": "1" }] }),
    ] {
        post(&app, &session, &format!("{orders}/indexes"), &orders, form)
            .await
            .assert_redirect_back_with_errors(&["form"]);
    }

    post(
        &app,
        &session,
        &format!("{orders}/indexes"),
        &orders,
        json!({ "method": "btree", "keys": [{ "column": "id", "nulls": "never" }] }),
    )
    .await
    .assert_status(400);

    // Renamed; the name taken or unchanged is said on the field.
    put(
        &app,
        &session,
        &format!("{orders}/indexes/orders_lower_idx"),
        &orders,
        json!({ "name": "by lower note" }),
    )
    .await
    .assert_redirect_back_without_errors();

    assert!(definition("by lower note").await.is_some());

    for name in ["by customer", "by lower note"] {
        put(
            &app,
            &session,
            &format!("{orders}/indexes/by%20lower%20note"),
            &orders,
            json!({ "name": name }),
        )
        .await
        .assert_redirect_back_with_errors(&["name"]);
    }

    // An index of another table is not this table's to rename or drop.
    put(
        &app,
        &session,
        &format!("{orders}/indexes/customers_email"),
        &orders,
        json!({ "name": "mine" }),
    )
    .await
    .assert_status(404);
    delete(
        &app,
        &session,
        &format!("{orders}/indexes/customers_email"),
        &orders,
        json!({ "confirm": "customers_email" }),
    )
    .await
    .assert_status(404);

    assert!(definition("customers_email").await.is_some());

    // Dropping asks for the name.
    delete(
        &app,
        &session,
        &format!("{orders}/indexes/by%20customer"),
        &orders,
        json!({ "confirm": "by" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    delete(
        &app,
        &session,
        &format!("{orders}/indexes/by%20customer"),
        &orders,
        json!({ "confirm": "by customer", "concurrently": true, "cascade": true }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    delete(
        &app,
        &session,
        &format!("{orders}/indexes/by%20customer"),
        &orders,
        json!({ "confirm": "by customer", "concurrently": true }),
    )
    .await
    .assert_redirect_back_without_errors();

    assert!(definition("by customer").await.is_none());

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn constraints_are_added_validated_renamed_and_dropped(app: Application) {
    let scratch = Scratch::new("design_constraints").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());
    let orders = format!("{base}/tables/orders");

    conn.batch_execute(SCHEMA).await.unwrap();
    conn.batch_execute("INSERT INTO shop.orders VALUES (3, 1, -5, NULL)")
        .await
        .unwrap();

    let state = async |name: &str| -> Option<(String, bool)> {
        conn.query_opt(
            "SELECT contype::text, convalidated FROM pg_constraint WHERE conname = $1 AND connamespace = 'shop'::regnamespace",
            &[&name],
        )
        .await
        .unwrap()
        .map(|row| (row.get(0), row.get(1)))
    };

    for (form, name, expected) in [
        (
            json!({ "name": "orders_pk", "kind": "primary-key", "columns": ["id"] }),
            "orders_pk",
            ("p", true),
        ),
        (
            json!({ "name": "orders_unique", "kind": "unique", "columns": ["id", "customer_id"], "nulls_not_distinct": true }),
            "orders_unique",
            ("u", true),
        ),
        (
            json!({ "name": "orders_net", "kind": "check", "expression": "net >= 0", "not_valid": true }),
            "orders_net",
            ("c", false),
        ),
        (
            json!({
                "name": "orders_customer",
                "kind": "foreign",
                "columns": ["customer_id"],
                "reference_schema": "shop",
                "reference_table": "customers",
                "referenced": ["id"],
                "on_delete": "cascade",
                "on_update": "restrict",
                "deferrable": true,
            }),
            "orders_customer",
            ("f", true),
        ),
    ] {
        post(&app, &session, &format!("{orders}/constraints"), &orders, form)
            .await
            .assert_redirect_back_without_errors();

        assert_eq!(state(name).await, Some((expected.0.into(), expected.1)), "{name}");
    }

    let actions: (String, String) = {
        let row = conn
            .query_one(
                "SELECT confdeltype::text, confupdtype::text FROM pg_constraint WHERE conname = 'orders_customer'",
                &[],
            )
            .await
            .unwrap();

        (row.get(0), row.get(1))
    };

    assert_eq!(actions, ("c".to_owned(), "r".to_owned()));

    // Refused, each on the form: a bad check, a key of nothing, a foreign key that points nowhere, rows that break it.
    for form in [
        json!({ "kind": "check", "expression": "nope > 0" }),
        json!({ "kind": "unique", "columns": [] }),
        json!({ "kind": "foreign", "columns": ["id"], "reference_schema": "shop", "reference_table": "nowhere", "referenced": ["id"] }),
        json!({ "kind": "check", "expression": "net > 15" }),
        json!({ "kind": "primary-key", "columns": ["note"] }),
    ] {
        post(&app, &session, &format!("{orders}/constraints"), &orders, form)
            .await
            .assert_redirect_back_with_errors(&["form"]);
    }

    post(
        &app,
        &session,
        &format!("{orders}/constraints"),
        &orders,
        json!({ "kind": "check" }),
    )
    .await
    .assert_redirect_back_with_errors(&["expression"]);
    post(
        &app,
        &session,
        &format!("{orders}/constraints"),
        &orders,
        json!({ "kind": "foreign", "columns": ["customer_id"] }),
    )
    .await
    .assert_redirect_back_with_errors(&["reference_table"]);
    post(
        &app,
        &session,
        &format!("{orders}/constraints"),
        &orders,
        json!({ "kind": "mystery" }),
    )
    .await
    .assert_status(400);

    // A row that was there before the check keeps it from being validated until it is fixed.
    post(
        &app,
        &session,
        &format!("{orders}/constraints/orders_net/validation"),
        &orders,
        json!({}),
    )
    .await
    .assert_redirect_back_with_errors(&["form"]);
    conn.batch_execute("UPDATE shop.orders SET net = 1 WHERE id = 3")
        .await
        .unwrap();
    post(
        &app,
        &session,
        &format!("{orders}/constraints/orders_net/validation"),
        &orders,
        json!({}),
    )
    .await
    .assert_redirect_back_without_errors();

    assert_eq!(state("orders_net").await, Some(("c".into(), true)));

    // Renamed, and dropped with the name; the key others point at needs `cascade`.
    put(
        &app,
        &session,
        &format!("{orders}/constraints/orders_net"),
        &orders,
        json!({ "name": "orders_not_negative" }),
    )
    .await
    .assert_redirect_back_without_errors();

    assert!(state("orders_net").await.is_none() && state("orders_not_negative").await.is_some());

    put(
        &app,
        &session,
        &format!("{orders}/constraints/orders_not_negative"),
        &orders,
        json!({ "name": "orders_not_negative" }),
    )
    .await
    .assert_redirect_back_with_errors(&["name"]);

    let customers = format!("{base}/tables/customers");

    delete(
        &app,
        &session,
        &format!("{customers}/constraints/customers_pkey"),
        &customers,
        json!({ "confirm": "customers_pkey" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    delete(
        &app,
        &session,
        &format!("{customers}/constraints/customers_pkey"),
        &customers,
        json!({ "confirm": "customers_pkey", "cascade": true }),
    )
    .await
    .assert_redirect_back_without_errors();

    assert!(state("customers_pkey").await.is_none() && state("orders_customer").await.is_none());

    // One table's constraint isn't another's, a name must be typed, and only tables have them.
    delete(
        &app,
        &session,
        &format!("{orders}/constraints/orders_pk"),
        &orders,
        json!({ "confirm": "wrong" }),
    )
    .await
    .assert_redirect_back_with_errors(&["confirm"]);
    delete(
        &app,
        &session,
        &format!("{customers}/constraints/orders_pk"),
        &customers,
        json!({ "confirm": "orders_pk" }),
    )
    .await
    .assert_status(404);
    post(
        &app,
        &session,
        &format!("{base}/views/big/constraints"),
        &format!("{base}/views/big"),
        json!({ "kind": "check", "expression": "true" }),
    )
    .await
    .assert_status(404);

    assert!(state("orders_pk").await.is_some());

    let page = app.get(&orders).with_cookies_from(&session).await;

    assert!(
        value_of(&page, "structure")["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .any(|constraint| constraint["name"] == "orders_pk")
    );

    drop(conn);
    scratch.drop(&[]).await;
}

#[laravel::test]
async fn a_table_is_created_in_a_schema_and_its_page_opens(app: Application) {
    let scratch = Scratch::new("design_create").await;
    let session = sign_in(&app, "postgres", "postgres").await;
    let conn = scratch.connect().await;
    let base = format!("{}/schemas/shop", scratch.page());
    let tables = format!("{base}/tables");

    conn.batch_execute(SCHEMA).await.unwrap();

    // The blank fields of the form arrive as nulls: the optional ones are simply left out.
    post(
        &app,
        &session,
        &tables,
        &base,
        json!({
            "name": " Fresh Table ",
            "comment": "made here",
            "columns": [
                { "name": "id", "data_type": "bigint", "not_null": false, "default": "", "identity": "by_default", "comment": "" },
                { "name": "label", "data_type": "varchar(40)", "not_null": true, "default": "'none'", "identity": "", "comment": "what it is" },
            ],
            "primary_key": ["id"],
        }),
    )
    .await
    .assert_redirect_to(format!("{base}/tables/Fresh%20Table"));

    let columns: Vec<(String, String)> = conn
        .query(
            "SELECT attname::text, format_type(atttypid, atttypmod) FROM pg_attribute
              WHERE attrelid = 'shop.\"Fresh Table\"'::regclass AND attnum > 0 AND NOT attisdropped ORDER BY attnum",
            &[],
        )
        .await
        .unwrap()
        .iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();

    assert_eq!(
        columns,
        [
            ("id".to_owned(), "bigint".to_owned()),
            ("label".to_owned(), "character varying(40)".to_owned())
        ]
    );

    // Its page opens, with the primary key it was given.
    let page = app
        .get(format!("{base}/tables/Fresh%20Table"))
        .with_cookies_from(&session)
        .await;

    page.assert_inertia().component("Relations/Show");

    assert!(
        value_of(&page, "structure")["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .any(|constraint| constraint["kind"] == "primary-key")
    );

    // Refused, each on the form and creating nothing.
    for form in [
        json!({ "name": "no_columns", "columns": [] }),
        json!({ "name": "Fresh Table", "columns": [{ "name": "a", "data_type": "int" }] }),
        json!({ "name": "unknown_type", "columns": [{ "name": "a", "data_type": "nope" }] }),
        json!({ "name": "no_type", "columns": [{ "name": "a" }] }),
        json!({ "name": "no_name", "columns": [{ "data_type": "int" }] }),
        json!({ "name": "twice", "columns": [{ "name": "a", "data_type": "int" }, { "name": "a", "data_type": "int" }] }),
        json!({ "name": "key", "columns": [{ "name": "a", "data_type": "int" }], "primary_key": ["z"] }),
        json!({ "name": "hostile", "columns": [{ "name": "a", "data_type": "int", "default": "1); DROP TABLE shop.orders; --" }] }),
    ] {
        post(&app, &session, &tables, &base, form)
            .await
            .assert_redirect_back_with_errors(&["form"]);
    }

    post(&app, &session, &tables, &base, json!({ "name": "", "columns": [] }))
        .await
        .assert_redirect_back_with_errors(&["name"]);
    post(
        &app,
        &session,
        &tables,
        &base,
        json!({ "name": "odd", "columns": [{ "name": "a", "data_type": "int", "identity": "sometimes" }] }),
    )
    .await
    .assert_status(400);
    post(
        &app,
        &session,
        &format!("{}/schemas/nowhere/tables", scratch.page()),
        &base,
        json!({ "name": "t", "columns": [{ "name": "a", "data_type": "int" }] }),
    )
    .await
    .assert_status(404);

    let left: i64 = conn
        .query_one(
            "SELECT count(*) FROM pg_class WHERE relnamespace = 'shop'::regnamespace AND relkind = 'r'",
            &[],
        )
        .await
        .unwrap()
        .get(0);

    assert_eq!(left, 3, "customers, orders and the one that was created: nothing else");

    drop(conn);
    scratch.drop(&[]).await;
}
