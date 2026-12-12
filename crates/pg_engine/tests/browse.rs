mod common;

use pg_engine::Error;
use pg_engine::browse::{self, Condition, Operator, Request, Sort};

use common::{Scratch, code, servers};

const SCHEMA: &str = "
    CREATE SCHEMA shop;
    CREATE TYPE shop.mood AS ENUM ('sad', 'ok', 'happy');
    CREATE TABLE shop.things (
        id int PRIMARY KEY,
        big bigint,
        price numeric(12,4),
        label text,
        active boolean,
        meta jsonb,
        photo bytea,
        seen timestamptz,
        born date,
        tags text[],
        token uuid,
        feeling shop.mood
    );
    INSERT INTO shop.things VALUES
        (1, 9223372036854775807, 12345.6789, 'alpha', true, '{\"a\": [1, 2]}', '\\xdeadbeef', '2026-12-11 10:00:00+00', '2026-12-11', '{x,y}', 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11', 'happy'),
        (2, -1, 0.5, 'Beta', false, NULL, NULL, NULL, NULL, NULL, NULL, NULL),
        (3, NULL, NULL, NULL, NULL, '[]', '', NULL, NULL, '{}', NULL, 'sad'),
        (4, 4, 100, 'alphabet 50% off', true, 'null', NULL, NULL, NULL, NULL, NULL, 'ok');
    CREATE TABLE shop.loose (a int, b text);
    INSERT INTO shop.loose SELECT g, 'row ' || g FROM generate_series(1, 7) g;
    CREATE TABLE shop.pairs (a int, b text, note text, PRIMARY KEY (a, b));
    INSERT INTO shop.pairs VALUES (1, 'x', 'one x'), (1, 'y', 'one y'), (2, 'x', 'two x');
    CREATE TABLE shop.maybe (a int UNIQUE, b int NOT NULL UNIQUE, c text);
    CREATE TABLE shop.children (id serial PRIMARY KEY, thing_id int REFERENCES shop.things (id), owner_a int, owner_b text,
                                FOREIGN KEY (owner_a, owner_b) REFERENCES shop.pairs (a, b));
    CREATE VIEW shop.seen_things AS SELECT id, label FROM shop.things WHERE seen IS NOT NULL;
    CREATE MATERIALIZED VIEW shop.counts AS SELECT label, count(*) AS n FROM shop.things GROUP BY 1;
    CREATE UNIQUE INDEX counts_label ON shop.counts (label);
    CREATE SEQUENCE shop.tickets;";

fn request(limit: i64) -> Request {
    Request {
        limit,
        ..Request::default()
    }
}

fn condition(column: &str, operator: Operator, value: &str) -> Condition {
    Condition {
        column: column.to_owned(),
        operator,
        value: value.to_owned(),
    }
}

fn sort(column: &str, descending: bool) -> Sort {
    Sort {
        column: column.to_owned(),
        descending,
    }
}

fn some(value: &str) -> Option<String> {
    Some(value.to_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_relation_describes_its_columns_key_and_foreign_keys() {
    for server in servers() {
        let scratch = Scratch::new(&server, "browse_describe").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let describe = async |name: &str| browse::describe(&scratch.client, "shop", name).await.unwrap();
        let things = describe("things").await.unwrap();
        let types: Vec<(&str, &str, &str)> = things
            .columns
            .iter()
            .map(|column| {
                (
                    column.name.as_str(),
                    column.type_name.as_str(),
                    column.category.as_str(),
                )
            })
            .collect();

        assert_eq!(things.key, ["id"], "{label}");
        assert!(things.editable(), "{label}");
        assert_eq!(things.columns[2].data_type, "numeric(12,4)", "{label}");
        assert!(things.columns[0].not_null && !things.columns[1].not_null, "{label}");
        assert_eq!(
            types,
            [
                ("id", "int4", "N"),
                ("big", "int8", "N"),
                ("price", "numeric", "N"),
                ("label", "text", "S"),
                ("active", "bool", "B"),
                ("meta", "jsonb", "U"),
                ("photo", "bytea", "U"),
                ("seen", "timestamptz", "D"),
                ("born", "date", "D"),
                ("tags", "_text", "A"),
                ("token", "uuid", "U"),
                ("feeling", "mood", "E"),
            ],
            "{label}"
        );

        assert_eq!(
            describe("pairs").await.unwrap().key,
            ["a", "b"],
            "{label}: a composite primary key"
        );
        assert!(
            describe("loose").await.unwrap().key.is_empty(),
            "{label}: no key at all"
        );
        assert_eq!(
            describe("maybe").await.unwrap().key,
            ["b"],
            "{label}: the unique index whose column can't be null, not the one that can"
        );

        let children = describe("children").await.unwrap();

        assert_eq!(children.foreign_keys.len(), 2, "{label}");
        assert_eq!(children.foreign_keys[0].columns, ["owner_a", "owner_b"], "{label}");
        assert_eq!(
            (
                children.foreign_keys[0].table.as_str(),
                &children.foreign_keys[0].referenced_columns[..]
            ),
            ("pairs", &["a".to_owned(), "b".to_owned()][..]),
            "{label}"
        );
        assert_eq!(children.foreign_keys[1].table, "things", "{label}");

        // Views and materialized views are read-only, however unique their indexes.
        assert!(!describe("seen_things").await.unwrap().editable(), "{label}");
        assert!(!describe("counts").await.unwrap().editable(), "{label}");
        assert!(
            describe("tickets").await.is_none(),
            "{label}: a sequence has no rows to browse"
        );
        assert!(describe("nope").await.is_none(), "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn values_come_back_as_exact_text() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "browse_values").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let table = browse::describe(&scratch.client, "shop", "things")
            .await
            .unwrap()
            .unwrap();
        let page = browse::rows(&mut scratch.client, "shop", "things", &table, &request(50))
            .await
            .unwrap();

        assert_eq!(page.rows.len(), 4, "{label}");
        assert_eq!(
            (page.total, page.total_exact, page.has_more),
            (4, true, false),
            "{label}"
        );
        assert!(page.truncated.is_empty(), "{label}");
        assert_eq!(
            page.rows[0],
            [
                some("1"),
                some("9223372036854775807"),
                some("12345.6789"),
                some("alpha"),
                some("true"),
                some("{\"a\": [1, 2]}"),
                some("\\xdeadbeef"),
                some("2026-12-11 10:00:00+00"),
                some("2026-12-11"),
                some("{x,y}"),
                some("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
                some("happy"),
            ],
            "{label}: bigint and numeric keep every digit, and a time keeps its zone"
        );
        assert_eq!(page.rows[1][4], some("false"), "{label}");
        assert_eq!(page.rows[1][5], None, "{label}: NULL is not the text `NULL`");
        assert_eq!(page.rows[2][6], some("\\x"), "{label}: an empty bytea is not NULL");
        assert_eq!(page.rows[2][9], some("{}"), "{label}");
        assert_eq!(page.rows[3][5], some("null"), "{label}: a JSON null is not an SQL NULL");
        assert!(
            page.sql
                .starts_with("SELECT * FROM \"shop\".\"things\" ORDER BY \"id\" LIMIT 50 OFFSET 0"),
            "{label}: {}",
            page.sql
        );

        let view = browse::describe(&scratch.client, "shop", "seen_things")
            .await
            .unwrap()
            .unwrap();
        let rows = browse::rows(&mut scratch.client, "shop", "seen_things", &view, &request(10))
            .await
            .unwrap();

        assert_eq!(rows.rows, [[some("1"), some("alpha")]], "{label}");

        let counts = browse::describe(&scratch.client, "shop", "counts")
            .await
            .unwrap()
            .unwrap();
        let rows = browse::rows(&mut scratch.client, "shop", "counts", &counts, &request(10))
            .await
            .unwrap();

        assert_eq!(rows.rows.len(), 4, "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn rows_are_paged_sorted_filtered_and_counted() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "browse_paging").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;
        scratch
            .run("CREATE TABLE shop.big (id int PRIMARY KEY, n int); INSERT INTO shop.big SELECT g, g % 7 FROM generate_series(1, 10500) g")
            .await;

        let loose = browse::describe(&scratch.client, "shop", "loose")
            .await
            .unwrap()
            .unwrap();
        let first =
            |page: &browse::Rows| -> Vec<String> { page.rows.iter().map(|row| row[0].clone().unwrap()).collect() };

        // 7 rows, 3 per page: the next page exists until the last, and the total is known from the page that ends.
        let page = browse::rows(&mut scratch.client, "shop", "loose", &loose, &request(3))
            .await
            .unwrap();

        assert_eq!(
            (page.rows.len(), page.has_more, page.total, page.total_exact),
            (3, true, 7, true),
            "{label}"
        );

        let page = browse::rows(
            &mut scratch.client,
            "shop",
            "loose",
            &loose,
            &Request {
                offset: 6,
                limit: 3,
                ..Request::default()
            },
        )
        .await
        .unwrap();

        assert_eq!((page.rows.len(), page.has_more, page.total), (1, false, 7), "{label}");

        let past = browse::rows(
            &mut scratch.client,
            "shop",
            "loose",
            &loose,
            &Request {
                offset: 60,
                limit: 3,
                ..Request::default()
            },
        )
        .await
        .unwrap();

        assert!(past.rows.is_empty() && !past.has_more, "{label}");

        let by = |sorts: Vec<Sort>| Request {
            limit: 4,
            sort: sorts,
            ..Request::default()
        };
        let page = browse::rows(&mut scratch.client, "shop", "loose", &loose, &by(vec![sort("a", true)]))
            .await
            .unwrap();

        assert_eq!(first(&page), ["7", "6", "5", "4"], "{label}");

        let things = browse::describe(&scratch.client, "shop", "things")
            .await
            .unwrap()
            .unwrap();
        let page = browse::rows(
            &mut scratch.client,
            "shop",
            "things",
            &things,
            &by(vec![sort("active", false), sort("id", true)]),
        )
        .await
        .unwrap();

        assert_eq!(
            first(&page),
            ["2", "4", "1", "3"],
            "{label}: false, then true, then NULL; ties by the second criterion"
        );

        // Filters.
        let with = |conditions: Vec<Condition>| Request {
            limit: 50,
            conditions,
            ..Request::default()
        };
        let ids = async |scratch: &mut Scratch, request: Request| {
            let page = browse::rows(&mut scratch.client, "shop", "things", &things, &request)
                .await
                .unwrap();

            first(&page)
        };

        assert_eq!(
            ids(&mut scratch, with(vec![condition("id", Operator::Ge, "2")])).await,
            ["2", "3", "4"],
            "{label}"
        );
        assert_eq!(
            ids(
                &mut scratch,
                with(vec![
                    condition("id", Operator::Lt, "3"),
                    condition("active", Operator::Eq, "true")
                ])
            )
            .await,
            ["1"],
            "{label}"
        );
        assert_eq!(
            ids(
                &mut scratch,
                with(vec![condition("label", Operator::Contains, "ALPHA")])
            )
            .await,
            ["1", "4"],
            "{label}: ignoring case"
        );
        assert_eq!(
            ids(&mut scratch, with(vec![condition("label", Operator::Begins, "alpha")])).await,
            ["1", "4"],
            "{label}"
        );
        assert_eq!(
            ids(&mut scratch, with(vec![condition("label", Operator::Ends, "ta")])).await,
            ["2"],
            "{label}"
        );
        assert_eq!(
            ids(
                &mut scratch,
                with(vec![condition("label", Operator::Contains, "50% off")])
            )
            .await,
            ["4"],
            "{label}: % is a character, not a wildcard"
        );
        assert_eq!(
            ids(&mut scratch, with(vec![condition("label", Operator::Contains, "%")])).await,
            ["4"],
            "{label}"
        );
        assert_eq!(
            ids(&mut scratch, with(vec![condition("label", Operator::Null, "")])).await,
            ["3"],
            "{label}"
        );
        assert_eq!(
            ids(&mut scratch, with(vec![condition("meta", Operator::NotNull, "")])).await,
            ["1", "3", "4"],
            "{label}"
        );
        assert_eq!(
            ids(
                &mut scratch,
                with(vec![condition("big", Operator::Eq, "9223372036854775807")])
            )
            .await,
            ["1"],
            "{label}: no rounding"
        );
        assert_eq!(
            ids(&mut scratch, with(vec![condition("price", Operator::Gt, "0.50")])).await,
            ["1", "4"],
            "{label}: compared as numbers"
        );
        assert_eq!(
            ids(
                &mut scratch,
                with(vec![condition("seen", Operator::Eq, "2026-12-11 12:00:00+02")])
            )
            .await,
            ["1"],
            "{label}: compared as times"
        );
        assert_eq!(
            ids(&mut scratch, with(vec![condition("meta", Operator::Eq, "[]")])).await,
            ["3"],
            "{label}: compared as jsonb"
        );
        assert_eq!(
            ids(&mut scratch, with(vec![condition("feeling", Operator::Ne, "ok")])).await,
            ["1", "3"],
            "{label}: an enum"
        );
        assert_eq!(
            ids(&mut scratch, with(vec![condition("id", Operator::Eq, "999")])).await,
            Vec::<String>::new(),
            "{label}"
        );

        // A value that isn't one of the column's type is PostgreSQL's to refuse, and the page stays unharmed.
        let refused = browse::rows(
            &mut scratch.client,
            "shop",
            "things",
            &things,
            &with(vec![condition("id", Operator::Eq, "abc")]),
        )
        .await;

        assert_eq!(code(refused), "22P02", "{label}");
        assert_eq!(
            ids(&mut scratch, request(50)).await.len(),
            4,
            "{label}: the connection is fine after a refusal"
        );

        let invalid = browse::rows(
            &mut scratch.client,
            "shop",
            "things",
            &things,
            &with(vec![condition("nope", Operator::Eq, "1")]),
        )
        .await;

        assert!(matches!(invalid, Err(Error::Invalid(_))), "{label}");

        // The count stops at 10 000 and says so.
        let big = browse::describe(&scratch.client, "shop", "big").await.unwrap().unwrap();
        let page = browse::rows(&mut scratch.client, "shop", "big", &big, &request(50))
            .await
            .unwrap();

        assert_eq!(
            (page.total, page.total_exact, page.has_more),
            (browse::COUNT_CAP, false, true),
            "{label}"
        );

        let filtered = Request {
            limit: 50,
            conditions: vec![condition("n", Operator::Eq, "3")],
            ..Request::default()
        };
        let page = browse::rows(&mut scratch.client, "shop", "big", &big, &filtered)
            .await
            .unwrap();

        assert_eq!(
            (page.total, page.total_exact),
            (1500, true),
            "{label}: a filter that leaves few rows is counted exactly"
        );

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_key_sorts_as_its_own_type_not_as_the_text_it_is_read_as() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "browse_key_order").await;
        let label = &server.label;

        scratch
            .run("CREATE TABLE numbered (id int PRIMARY KEY, n int); INSERT INTO numbered SELECT g, 13 - g FROM generate_series(1, 12) g")
            .await;

        let table = browse::describe(&scratch.client, "public", "numbered")
            .await
            .unwrap()
            .unwrap();
        let ids = async |scratch: &mut Scratch, sorts: Vec<Sort>| -> Vec<String> {
            let request = Request {
                limit: 20,
                sort: sorts,
                ..Request::default()
            };
            let page = browse::rows(&mut scratch.client, "public", "numbered", &table, &request)
                .await
                .unwrap();

            page.rows.iter().map(|row| row[0].clone().unwrap()).collect()
        };
        let numbers: Vec<String> = (1..=12).map(|n| n.to_string()).collect();
        let reversed: Vec<String> = (1..=12).rev().map(|n| n.to_string()).collect();

        assert_eq!(
            ids(&mut scratch, vec![]).await,
            numbers,
            "{label}: the default order, by the key"
        );
        assert_eq!(
            ids(&mut scratch, vec![sort("id", true)]).await,
            reversed,
            "{label}: the key, descending"
        );
        assert_eq!(
            ids(&mut scratch, vec![sort("n", false)]).await,
            reversed,
            "{label}: another column"
        );

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_value_is_cut_and_marked_but_a_key_never_is() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "browse_truncate").await;
        let label = &server.label;

        scratch
            .run(
                "CREATE TABLE long_values (code text PRIMARY KEY, body text, blob bytea, edge text);
                 INSERT INTO long_values VALUES (repeat('k', 1500), repeat('é', 1500), decode(repeat('ab', 900), 'hex'), repeat('x', 1000)),
                                                ('short', 'ok', decode('abcd', 'hex'), repeat('y', 1001))",
            )
            .await;

        let table = browse::describe(&scratch.client, "public", "long_values")
            .await
            .unwrap()
            .unwrap();
        let page = browse::rows(&mut scratch.client, "public", "long_values", &table, &request(10))
            .await
            .unwrap();

        // Ordered by the key: `kkkk…` comes before `short`.
        assert_eq!(
            page.rows[0][0].as_ref().unwrap().len(),
            1500,
            "{label}: the key is whole"
        );
        assert_eq!(
            page.rows[0][1].as_ref().unwrap().chars().count(),
            browse::MAX_CELL,
            "{label}: cut by characters, not bytes"
        );
        assert_eq!(page.rows[0][2].as_ref().unwrap().len(), browse::MAX_CELL, "{label}");
        assert!(page.rows[0][2].as_ref().unwrap().starts_with("\\xabab"), "{label}");
        assert_eq!(
            page.rows[0][3].as_ref().unwrap().len(),
            1000,
            "{label}: exactly the limit is whole"
        );
        assert_eq!(page.rows[1][3].as_ref().unwrap().len(), 1000, "{label}");
        assert_eq!(page.truncated, [[0, 1], [0, 2], [1, 3]], "{label}");
        assert_eq!(page.rows[1][2], some("\\xabcd"), "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn rows_are_deleted_by_their_key_all_or_nothing() {
    for server in servers() {
        let scratch = Scratch::new(&server, "browse_delete").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let count = async |table: &str| -> i64 {
            scratch
                .client
                .query_one(&format!("SELECT count(*) FROM shop.{table}"), &[])
                .await
                .unwrap()
                .get(0)
        };
        let keys = |rows: &[&[&str]]| -> Vec<Vec<String>> {
            rows.iter()
                .map(|row| row.iter().map(|value| (*value).to_owned()).collect())
                .collect()
        };
        let things = browse::describe(&scratch.client, "shop", "things")
            .await
            .unwrap()
            .unwrap();

        // A key that doesn't convert, after one that does: nothing is deleted.
        let refused = browse::delete(&scratch.client, "shop", "things", &things, &keys(&[&["2"], &["abc"]])).await;

        assert_eq!(code(refused), "22P02", "{label}");
        assert_eq!(count("things").await, 4, "{label}");

        assert_eq!(
            browse::delete(
                &scratch.client,
                "shop",
                "things",
                &things,
                &keys(&[&["2"], &["3"], &["99"]])
            )
            .await
            .unwrap(),
            2,
            "{label}: 99 isn't there"
        );
        assert_eq!(count("things").await, 2, "{label}");

        let pairs = browse::describe(&scratch.client, "shop", "pairs")
            .await
            .unwrap()
            .unwrap();

        assert_eq!(
            browse::delete(&scratch.client, "shop", "pairs", &pairs, &keys(&[&["1", "y"]]))
                .await
                .unwrap(),
            1,
            "{label}"
        );
        assert_eq!(count("pairs").await, 2, "{label}: only (1, y) went, not (1, x)");

        // What can't be told apart, or isn't a table, or is asked for badly, is refused before it reaches the server.
        let loose = browse::describe(&scratch.client, "shop", "loose")
            .await
            .unwrap()
            .unwrap();
        let view = browse::describe(&scratch.client, "shop", "seen_things")
            .await
            .unwrap()
            .unwrap();

        for (table, name, rows) in [
            (&loose, "loose", keys(&[&["1"]])),
            (&view, "seen_things", keys(&[&["1"]])),
            (&things, "things", keys(&[])),
            (&things, "things", keys(&[&["1", "extra"]])),
            (&pairs, "pairs", keys(&[&["1"]])),
        ] {
            let result = browse::delete(&scratch.client, "shop", name, table, &rows).await;

            assert!(matches!(result, Err(Error::Invalid(_))), "{label}: {name}: {result:?}");
        }

        assert_eq!(count("loose").await, 7, "{label}");

        // A row that others reference can't go: PostgreSQL says so and the rest stays.
        scratch.run("INSERT INTO shop.children (thing_id) VALUES (1)").await;

        assert_eq!(
            code(browse::delete(&scratch.client, "shop", "things", &things, &keys(&[&["1"]])).await),
            "23503",
            "{label}"
        );

        scratch.finish().await;
    }
}
