mod common;

use pg_engine::Error;
use pg_engine::browse::{self, Table};
use pg_engine::edit::{self, Change, MAX_FIELD, Value};

use common::{Scratch, code, servers};

const SCHEMA: &str = "
    CREATE SCHEMA shop;
    CREATE TYPE shop.mood AS ENUM ('sad', 'ok', 'happy');
    CREATE TABLE shop.items (
        id serial PRIMARY KEY,
        label text NOT NULL,
        price numeric(10,2),
        active boolean DEFAULT true,
        meta jsonb,
        born date,
        tags text[],
        feeling shop.mood,
        doubled numeric GENERATED ALWAYS AS (coalesce(price, 0) * 2) STORED
    );
    CREATE TABLE shop.tickets (id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY, who text);
    CREATE TABLE shop.plain (a int, b text);
    CREATE TABLE shop.pairs (a int, b text, note text, PRIMARY KEY (a, b));
    INSERT INTO shop.pairs VALUES (1, 'x', 'one x'), (1, 'y', 'one y');
    CREATE VIEW shop.seen AS SELECT a, b FROM shop.plain;";

fn text(column: &str, value: &str) -> Change {
    Change {
        column: column.to_owned(),
        value: Value::Text(value.to_owned()),
    }
}

fn null(column: &str) -> Change {
    Change {
        column: column.to_owned(),
        value: Value::Null,
    }
}

fn default(column: &str) -> Change {
    Change {
        column: column.to_owned(),
        value: Value::Default,
    }
}

fn key(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn some(value: &str) -> Option<String> {
    Some(value.to_owned())
}

async fn describe(scratch: &Scratch, name: &str) -> Table {
    browse::describe(&scratch.client, "shop", name).await.unwrap().unwrap()
}

fn invalid<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    match result {
        Err(Error::Invalid(message)) => message,
        other => panic!("expected an invalid request, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_column_says_what_fills_it_when_a_row_leaves_it_out() {
    for server in servers() {
        let scratch = Scratch::new(&server, "edit_describe").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let items = describe(&scratch, "items").await;
        let column = |name: &str| items.columns.iter().find(|column| column.name == name).unwrap();

        assert!(column("id").default.as_deref().unwrap().contains("nextval"), "{label}");
        assert_eq!(column("active").default.as_deref(), Some("true"), "{label}");
        assert_eq!(column("label").default, None, "{label}");
        assert!(column("doubled").generated, "{label}");
        assert_eq!(column("doubled").default, None, "{label}: a generation isn't a default");
        assert!(column("doubled").locked() && !column("label").locked(), "{label}");
        assert_eq!(
            column("feeling").enum_values.as_deref(),
            Some(&["sad".to_owned(), "ok".to_owned(), "happy".to_owned()][..]),
            "{label}"
        );
        assert_eq!(column("price").enum_values, None, "{label}");

        let tickets = describe(&scratch, "tickets").await;

        assert_eq!(tickets.columns[0].identity, Some("always"), "{label}");
        assert!(tickets.columns[0].locked(), "{label}");
        assert!(items.writable && !describe(&scratch, "seen").await.writable, "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_row_is_inserted_with_what_was_given_and_the_defaults_for_the_rest() {
    for server in servers() {
        let scratch = Scratch::new(&server, "edit_insert").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let items = describe(&scratch, "items").await;
        let client = &scratch.client;
        let hostile = "x'); DROP TABLE shop.items; --";

        // The key comes back so the page can show the row.
        let first = edit::insert(
            client,
            "shop",
            "items",
            &items,
            &[
                text("label", hostile),
                text("price", "12.345"),
                text("meta", "{\"a\": [1, 2]}"),
                text("born", "2026-12-11"),
                text("tags", "{x,\"y z\"}"),
                text("feeling", "ok"),
                default("active"),
                default("doubled"),
            ],
        )
        .await
        .unwrap();

        assert_eq!(first, ["1"], "{label}");

        let stored = edit::row(client, "shop", "items", &items, &first)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(
            stored.values,
            [
                some("1"),
                some(hostile),
                some("12.35"),
                some("true"),
                some("{\"a\": [1, 2]}"),
                some("2026-12-11"),
                some("{x,\"y z\"}"),
                some("ok"),
                some("24.70")
            ],
            "{label}: typed by PostgreSQL, the default applied, the generated column computed"
        );

        // Giving only what matters leaves the rest at its default, and an empty text is a value, not a NULL.
        let second = edit::insert(client, "shop", "items", &items, &[text("label", ""), null("price")])
            .await
            .unwrap();

        assert_eq!(second, ["2"], "{label}");
        assert_eq!(
            edit::row(client, "shop", "items", &items, &second)
                .await
                .unwrap()
                .unwrap()
                .values[1..4],
            [some(""), None, some("true")],
            "{label}"
        );

        // A table that is all defaults takes an empty row.
        let tickets = describe(&scratch, "tickets").await;

        assert_eq!(
            edit::insert(client, "shop", "tickets", &tickets, &[]).await.unwrap(),
            ["1"],
            "{label}"
        );
        assert_eq!(
            edit::insert(client, "shop", "tickets", &tickets, &[default("id"), text("who", "me")])
                .await
                .unwrap(),
            ["2"],
            "{label}"
        );

        // No key to return, and still inserted.
        let plain = describe(&scratch, "plain").await;

        assert!(
            edit::insert(client, "shop", "plain", &plain, &[text("a", "7")])
                .await
                .unwrap()
                .is_empty(),
            "{label}"
        );

        let count: i64 = client
            .query_one("SELECT count(*) FROM shop.plain WHERE a = 7", &[])
            .await
            .unwrap()
            .get(0);

        assert_eq!(count, 1, "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_row_may_not_hold_is_refused_and_nothing_is_written() {
    for server in servers() {
        let scratch = Scratch::new(&server, "edit_refused").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let items = describe(&scratch, "items").await;
        let client = &scratch.client;
        let insert = async |changes: &[Change]| edit::insert(client, "shop", "items", &items, changes).await;

        assert_eq!(code(insert(&[null("label")]).await), "23502", "{label}: NOT NULL");
        assert_eq!(code(insert(&[]).await), "23502", "{label}: no label given");
        assert_eq!(
            code(insert(&[text("label", "a"), text("price", "lots")]).await),
            "22P02",
            "{label}: a number that isn't"
        );
        assert_eq!(
            code(insert(&[text("label", "a"), text("price", "123456789012")]).await),
            "22003",
            "{label}: out of the column's range"
        );
        assert_eq!(
            code(insert(&[text("label", "a"), text("feeling", "angry")]).await),
            "22P02",
            "{label}: not an enum label"
        );
        assert_eq!(
            code(insert(&[text("label", "a"), text("meta", "{nope")]).await),
            "22P02",
            "{label}: not JSON"
        );
        assert_eq!(
            code(insert(&[text("label", "a"), text("born", "2026-13-45")]).await),
            "22008",
            "{label}: not a date"
        );

        // PostgreSQL decides these two; the engine says so before asking it.
        assert!(
            invalid(insert(&[text("label", "a"), text("doubled", "1")]).await).contains("doubled"),
            "{label}"
        );
        assert!(
            invalid(
                edit::insert(
                    client,
                    "shop",
                    "tickets",
                    &describe(&scratch, "tickets").await,
                    &[text("id", "5")]
                )
                .await
            )
            .contains("id"),
            "{label}"
        );
        assert!(
            invalid(insert(&[text("nope", "1")]).await).contains("nope"),
            "{label}: only the table's own columns"
        );
        assert!(
            invalid(insert(&[text("label", "a"), text("label", "b")]).await).contains("twice"),
            "{label}"
        );
        assert!(
            invalid(insert(&[text("label", &"x".repeat(MAX_FIELD + 1))]).await).contains("longer"),
            "{label}"
        );
        assert!(
            invalid(
                edit::insert(
                    client,
                    "shop",
                    "seen",
                    &describe(&scratch, "seen").await,
                    &[text("a", "1")]
                )
                .await
            )
            .contains("table"),
            "{label}: a view takes no rows from here"
        );

        let count: i64 = client
            .query_one("SELECT count(*) FROM shop.items", &[])
            .await
            .unwrap()
            .get(0);

        assert_eq!(count, 0, "{label}: every refusal left the table empty");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_row_is_changed_by_its_key_and_only_in_the_columns_given() {
    for server in servers() {
        let scratch = Scratch::new(&server, "edit_update").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;
        scratch
            .run(
                "INSERT INTO shop.items (label, price, meta) VALUES ('one', 1, '[1]'), ('two', 2, NULL), ('three', 3, NULL)",
            )
            .await;

        let items = describe(&scratch, "items").await;
        let client = &scratch.client;
        let read = async |id: &str| {
            edit::row(client, "shop", "items", &items, &key(&[id]))
                .await
                .unwrap()
                .unwrap()
                .values
        };

        // Some columns changed, one set to NULL, one back to its default.
        assert_eq!(
            edit::update(
                client,
                "shop",
                "items",
                &items,
                &key(&["2"]),
                &[
                    text("label", "TWO"),
                    null("price"),
                    default("active"),
                    text("meta", "{\"k\": true}")
                ],
            )
            .await
            .unwrap(),
            Some(key(&["2"])),
            "{label}"
        );
        assert_eq!(
            read("2").await,
            [
                some("2"),
                some("TWO"),
                None,
                some("true"),
                some("{\"k\": true}"),
                None,
                None,
                None,
                some("0")
            ],
            "{label}"
        );
        assert_eq!(
            read("1").await[1],
            some("one"),
            "{label}: the other rows are as they were"
        );
        assert_eq!(read("3").await[1], some("three"), "{label}");

        // Changing the key says where the row is now.
        assert_eq!(
            edit::update(client, "shop", "items", &items, &key(&["3"]), &[text("id", "30")])
                .await
                .unwrap(),
            Some(key(&["30"])),
            "{label}"
        );
        assert!(
            edit::row(client, "shop", "items", &items, &key(&["3"]))
                .await
                .unwrap()
                .is_none(),
            "{label}"
        );

        // A row that went away, or never was, is `None`, not an error.
        assert_eq!(
            edit::update(client, "shop", "items", &items, &key(&["99"]), &[text("label", "x")])
                .await
                .unwrap(),
            None,
            "{label}"
        );

        // Refusals.
        assert_eq!(
            code(edit::update(client, "shop", "items", &items, &key(&["1"]), &[null("label")]).await),
            "23502",
            "{label}"
        );
        assert_eq!(
            code(edit::update(client, "shop", "items", &items, &key(&["1"]), &[text("id", "30")]).await),
            "23505",
            "{label}: the key of another row"
        );
        assert!(
            invalid(edit::update(client, "shop", "items", &items, &key(&["1"]), &[text("doubled", "9")]).await)
                .contains("doubled"),
            "{label}"
        );
        assert!(
            invalid(edit::update(client, "shop", "items", &items, &key(&["1"]), &[]).await).contains("nothing"),
            "{label}"
        );
        assert!(
            invalid(edit::update(client, "shop", "items", &items, &[], &[text("label", "x")]).await).contains("key"),
            "{label}: a key that isn't the table's"
        );
        assert_eq!(
            read("1").await[1],
            some("one"),
            "{label}: refused changes wrote nothing"
        );

        // A key of two columns, and a table with none.
        let pairs = describe(&scratch, "pairs").await;

        assert_eq!(
            edit::update(
                client,
                "shop",
                "pairs",
                &pairs,
                &key(&["1", "y"]),
                &[text("note", "changed")]
            )
            .await
            .unwrap(),
            Some(key(&["1", "y"])),
            "{label}"
        );
        assert_eq!(
            edit::row(client, "shop", "pairs", &pairs, &key(&["1", "y"]))
                .await
                .unwrap()
                .unwrap()
                .values,
            [some("1"), some("y"), some("changed")],
            "{label}"
        );
        assert_eq!(
            edit::row(client, "shop", "pairs", &pairs, &key(&["1", "x"]))
                .await
                .unwrap()
                .unwrap()
                .values[2],
            some("one x"),
            "{label}"
        );
        assert!(
            invalid(
                edit::update(
                    client,
                    "shop",
                    "plain",
                    &describe(&scratch, "plain").await,
                    &key(&["1"]),
                    &[text("a", "1")]
                )
                .await
            )
            .contains("key"),
            "{label}"
        );

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_row_comes_whole_and_a_value_too_long_for_a_form_is_marked() {
    for server in servers() {
        let scratch = Scratch::new(&server, "edit_row").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;
        scratch
            .run(&format!(
                "INSERT INTO shop.items (label, meta) VALUES (repeat('ñ', {}), '{{\"a\": 1}}'), (repeat('x', {}), NULL)",
                MAX_FIELD,
                MAX_FIELD + 5
            ))
            .await;

        let items = describe(&scratch, "items").await;
        let client = &scratch.client;
        let whole = edit::row(client, "shop", "items", &items, &key(&["1"]))
            .await
            .unwrap()
            .unwrap();

        assert_eq!(
            whole.values[1].as_deref().map(|text| text.chars().count()),
            Some(MAX_FIELD),
            "{label}"
        );
        assert!(whole.too_long.is_empty(), "{label}: exactly the limit still fits");
        assert_eq!(whole.values[4], some("{\"a\": 1}"), "{label}");

        let long = edit::row(client, "shop", "items", &items, &key(&["2"]))
            .await
            .unwrap()
            .unwrap();

        assert_eq!(long.too_long, [1], "{label}");
        assert_eq!(
            long.values[1].as_deref().map(|text| text.chars().count()),
            Some(MAX_FIELD),
            "{label}"
        );
        assert_eq!(long.values[4], None, "{label}");

        assert!(
            edit::row(client, "shop", "items", &items, &key(&["3"]))
                .await
                .unwrap()
                .is_none(),
            "{label}"
        );
        assert!(
            invalid(
                edit::row(
                    client,
                    "shop",
                    "plain",
                    &describe(&scratch, "plain").await,
                    &key(&["1"])
                )
                .await
            )
            .contains("key"),
            "{label}"
        );

        scratch.finish().await;
    }
}
