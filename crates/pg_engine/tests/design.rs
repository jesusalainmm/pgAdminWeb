mod common;

use pg_engine::Client;
use pg_engine::Error;
use pg_engine::design::columns::{self, ColumnChanges, Identity, NewColumn};
use pg_engine::design::constraints::{self, Action, Definition, NewConstraint};
use pg_engine::design::indexes::{self, Key, NewIndex, Nulls};
use pg_engine::design::resolve_type;
use pg_engine::design::tables::{self, NewTable};

use common::{Scratch, code, open, servers};

const SCHEMA: &str = "
    CREATE SCHEMA shop;
    CREATE TYPE shop.mood AS ENUM ('sad', 'ok');
    CREATE TABLE shop.customers (id int PRIMARY KEY, email text);
    CREATE TABLE shop.items (id int, label text, price numeric(10,2), note text);
    INSERT INTO shop.items VALUES (1, 'a', 1.5, NULL), (2, 'b', 2.5, 'x');";

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn column(name: &str, data_type: &str) -> NewColumn {
    NewColumn {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        ..NewColumn::default()
    }
}

fn key(name: &str) -> Key {
    Key {
        column: Some(name.to_owned()),
        ..Key::default()
    }
}

fn constraint(definition: Definition) -> NewConstraint {
    NewConstraint {
        name: None,
        definition,
        not_valid: false,
    }
}

fn invalid<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    match result {
        Err(Error::Invalid(message)) => message,
        other => panic!("expected an invalid request, got {other:?}"),
    }
}

async fn columns_of(client: &Client, table: &str) -> Vec<(String, String, bool)> {
    client
        .query(
            "SELECT attname::text, format_type(atttypid, atttypmod), attnotnull
               FROM pg_attribute WHERE attrelid = ('shop.' || $1)::regclass AND attnum > 0 AND NOT attisdropped
              ORDER BY attnum",
            &[&table],
        )
        .await
        .unwrap()
        .iter()
        .map(|row| (row.get(0), row.get(1), row.get(2)))
        .collect()
}

async fn exists(client: &Client, name: &str) -> bool {
    client
        .query_one("SELECT to_regclass($1) IS NOT NULL", &[&name])
        .await
        .unwrap()
        .get(0)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_type_is_what_the_catalog_says_it_is_and_nothing_else() {
    for server in servers() {
        let scratch = Scratch::new(&server, "design_types").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let client = &scratch.client;

        for (written, spelled) in [
            ("varchar(40)", "character varying(40)"),
            ("  numeric(10, 2) ", "numeric(10,2)"),
            ("text[]", "text[]"),
            ("timestamptz", "timestamp with time zone"),
            ("shop.mood", "shop.mood"),
        ] {
            assert_eq!(resolve_type(client, written).await.unwrap(), spelled, "{label}");
        }

        for hostile in ["nope", "int); DROP TABLE shop.items; --", "", "text\0"] {
            assert!(
                resolve_type(client, hostile).await.is_err() || hostile.is_empty(),
                "{label}: {hostile:?}"
            );
        }

        assert!(invalid(resolve_type(client, "nope").await).contains("nope"), "{label}");
        assert!(exists(client, "shop.items").await, "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn columns_are_added_changed_and_dropped() {
    for server in servers() {
        let scratch = Scratch::new(&server, "design_columns").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let mut client = open(&scratch.params).await;
        let add = async |client: &mut Client, new: NewColumn| columns::add(client, "shop", "items", &new).await;

        add(
            &mut client,
            NewColumn {
                not_null: true,
                default: Some("'new'".to_owned()),
                comment: Some("it's a state".to_owned()),
                ..column("state", "varchar(20)")
            },
        )
        .await
        .unwrap();
        add(
            &mut client,
            NewColumn {
                identity: Some(Identity::ByDefault),
                ..column("serial_no", "bigint")
            },
        )
        .await
        .unwrap();
        add(
            &mut client,
            NewColumn {
                generated: Some("price * 2".to_owned()),
                ..column("doubled", "numeric")
            },
        )
        .await
        .unwrap();

        assert_eq!(
            columns_of(&scratch.client, "items").await[4..],
            [
                ("state".to_owned(), "character varying(20)".to_owned(), true),
                ("serial_no".to_owned(), "bigint".to_owned(), true),
                ("doubled".to_owned(), "numeric".to_owned(), false),
            ],
            "{label}"
        );

        let comment: Option<String> = scratch
            .client
            .query_one(
                "SELECT col_description('shop.items'::regclass, (SELECT attnum FROM pg_attribute WHERE attrelid = 'shop.items'::regclass AND attname = 'state'))",
                &[],
            )
            .await
            .unwrap()
            .get(0);

        assert_eq!(comment.as_deref(), Some("it's a state"), "{label}");

        let doubled: Vec<String> = scratch
            .client
            .query("SELECT doubled::text FROM shop.items ORDER BY id", &[])
            .await
            .unwrap()
            .iter()
            .map(|row| row.get(0))
            .collect();

        assert_eq!(
            doubled,
            ["3.00", "5.00"],
            "{label}: the existing rows got their computed value"
        );

        // Refused: the name is taken, a NOT NULL column with no default meets rows, an empty type, two ways to fill.
        assert_eq!(
            code(add(&mut client, column("label", "text")).await),
            "42701",
            "{label}"
        );
        assert_eq!(
            code(
                add(
                    &mut client,
                    NewColumn {
                        not_null: true,
                        ..column("required", "int")
                    }
                )
                .await
            ),
            "23502",
            "{label}"
        );
        assert!(
            invalid(
                add(
                    &mut client,
                    NewColumn {
                        default: Some("1".to_owned()),
                        identity: Some(Identity::Always),
                        ..column("both", "int")
                    }
                )
                .await
            )
            .contains("only one"),
            "{label}"
        );

        // An expression is one expression: a second command can't ride along, and the table is untouched.
        let before = columns_of(&scratch.client, "items").await;

        for hostile in [
            "1; DROP TABLE shop.items",
            "1) , ADD COLUMN sneaky int DEFAULT (1; DROP TABLE shop.items",
        ] {
            assert!(
                add(
                    &mut client,
                    NewColumn {
                        default: Some(hostile.to_owned()),
                        ..column("sneak", "int")
                    }
                )
                .await
                .is_err(),
                "{label}: {hostile}"
            );
        }

        assert!(exists(&scratch.client, "shop.items").await, "{label}");
        assert_eq!(columns_of(&scratch.client, "items").await, before, "{label}");

        // A column that others are computed from can't change type; once the generated one is gone it can.
        assert_eq!(
            code(
                columns::alter(
                    &mut client,
                    "shop",
                    "items",
                    "price",
                    &ColumnChanges {
                        data_type: Some("integer".to_owned()),
                        ..ColumnChanges::default()
                    },
                )
                .await
            ),
            "0A000",
            "{label}"
        );

        columns::remove(&mut client, "shop", "items", "doubled", false)
            .await
            .unwrap();

        // Everything about one column changes together or not at all.
        columns::alter(
            &mut client,
            "shop",
            "items",
            "price",
            &ColumnChanges {
                name: Some("cents".to_owned()),
                data_type: Some("integer".to_owned()),
                using: Some("round(price * 100)::integer".to_owned()),
                not_null: Some(true),
                default: Some(Some("0".to_owned())),
                comment: Some(Some("in cents".to_owned())),
            },
        )
        .await
        .unwrap();

        let cents: Vec<i32> = scratch
            .client
            .query("SELECT cents FROM shop.items ORDER BY id", &[])
            .await
            .unwrap()
            .iter()
            .map(|row| row.get(0))
            .collect();

        assert_eq!(cents, [150, 250], "{label}");
        assert_eq!(
            columns_of(&scratch.client, "items").await[2],
            ("cents".to_owned(), "integer".to_owned(), true),
            "{label}"
        );

        // `note` holds a NULL, so NOT NULL is refused and the rename that came with it is undone.
        assert_eq!(
            code(
                columns::alter(
                    &mut client,
                    "shop",
                    "items",
                    "note",
                    &ColumnChanges {
                        name: Some("remark".to_owned()),
                        not_null: Some(true),
                        ..ColumnChanges::default()
                    },
                )
                .await
            ),
            "23502",
            "{label}"
        );
        assert_eq!(columns_of(&scratch.client, "items").await[3].0, "note", "{label}");

        // A type that can't be converted without saying how.
        assert_eq!(
            code(
                columns::alter(
                    &mut client,
                    "shop",
                    "items",
                    "label",
                    &ColumnChanges {
                        data_type: Some("integer".to_owned()),
                        ..ColumnChanges::default()
                    },
                )
                .await
            ),
            "42804",
            "{label}"
        );
        assert!(
            invalid(columns::alter(&mut client, "shop", "items", "label", &ColumnChanges::default()).await)
                .contains("nothing"),
            "{label}"
        );

        // Dropping: a view that reads the column stops it, unless everything that depends on it goes too.
        scratch
            .run("CREATE VIEW shop.labels AS SELECT label FROM shop.items")
            .await;

        assert_eq!(
            code(columns::remove(&mut client, "shop", "items", "label", false).await),
            "2BP01",
            "{label}"
        );
        assert!(exists(&scratch.client, "shop.labels").await, "{label}");

        columns::remove(&mut client, "shop", "items", "label", true)
            .await
            .unwrap();

        assert!(!exists(&scratch.client, "shop.labels").await, "{label}");
        assert!(
            !columns_of(&scratch.client, "items")
                .await
                .iter()
                .any(|(name, ..)| name == "label"),
            "{label}"
        );

        drop(client);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn indexes_are_created_renamed_and_dropped_with_or_without_blocking_writes() {
    for server in servers() {
        let scratch = Scratch::new(&server, "design_indexes").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let mut client = open(&scratch.params).await;
        let indexdef = async |name: &str| -> Option<String> {
            scratch
                .client
                .query_opt(
                    "SELECT indexdef FROM pg_indexes WHERE schemaname = 'shop' AND indexname = $1",
                    &[&name],
                )
                .await
                .unwrap()
                .map(|row| row.get(0))
        };
        let valid = async |name: &str| -> bool {
            scratch
                .client
                .query_one(
                    "SELECT indisvalid FROM pg_index WHERE indexrelid = ('shop.' || quote_ident($1))::regclass",
                    &[&name],
                )
                .await
                .unwrap()
                .get(0)
        };

        let methods = indexes::methods(&scratch.client).await.unwrap();

        assert_eq!(methods[0], "btree", "{label}");
        assert!(
            methods.contains(&"gin".to_owned()) && methods.contains(&"brin".to_owned()),
            "{label}"
        );

        indexes::create(
            &mut client,
            "shop",
            "items",
            &NewIndex {
                name: Some("by label".to_owned()),
                method: "btree".to_owned(),
                unique: true,
                keys: vec![
                    key("label"),
                    Key {
                        descending: true,
                        nulls: Nulls::Last,
                        ..key("price")
                    },
                ],
                include: names(&["note"]),
                predicate: Some("id > 0".to_owned()),
                concurrently: false,
            },
        )
        .await
        .unwrap();

        let definition = indexdef("by label").await.unwrap();

        assert!(
            definition.contains("UNIQUE INDEX \"by label\" ON shop.items USING btree"),
            "{label}: {definition}"
        );
        assert!(
            definition.contains("price DESC NULLS LAST") && definition.contains("INCLUDE (note)"),
            "{label}: {definition}"
        );
        assert!(definition.contains("WHERE (id > 0)"), "{label}: {definition}");

        // Without a name, with an expression, and without blocking writes.
        indexes::create(
            &mut client,
            "shop",
            "items",
            &NewIndex {
                method: "btree".to_owned(),
                keys: vec![Key {
                    expression: Some("lower(label)".to_owned()),
                    ..Key::default()
                }],
                concurrently: true,
                ..NewIndex::default()
            },
        )
        .await
        .unwrap();

        assert!(indexdef("items_lower_idx").await.is_some(), "{label}");
        assert!(valid("items_lower_idx").await, "{label}");

        // A concurrent unique build that meets duplicates fails and leaves an invalid index, which can be dropped.
        scratch.run("INSERT INTO shop.items VALUES (3, 'a', 9.9, NULL)").await;

        assert_eq!(
            code(
                indexes::create(
                    &mut client,
                    "shop",
                    "items",
                    &NewIndex {
                        name: Some("one label".to_owned()),
                        method: "btree".to_owned(),
                        unique: true,
                        keys: vec![key("label")],
                        concurrently: true,
                        ..NewIndex::default()
                    },
                )
                .await
            ),
            "23505",
            "{label}"
        );
        assert!(!valid("one label").await, "{label}");

        indexes::remove(&mut client, "shop", "one label", true, false)
            .await
            .unwrap();

        assert!(indexdef("one label").await.is_none(), "{label}");

        // Refused before or by the server: an unknown method, a bare index, both ways of dropping at once.
        assert!(
            invalid(
                indexes::create(
                    &mut client,
                    "shop",
                    "items",
                    &NewIndex {
                        method: "btree\"; DROP TABLE shop.items; --".to_owned(),
                        keys: vec![key("id")],
                        ..NewIndex::default()
                    },
                )
                .await
            )
            .contains("no index method"),
            "{label}"
        );
        assert_eq!(
            code(
                indexes::create(
                    &mut client,
                    "shop",
                    "items",
                    &NewIndex {
                        method: "btree".to_owned(),
                        keys: vec![key("nope")],
                        ..NewIndex::default()
                    },
                )
                .await
            ),
            "42703",
            "{label}"
        );
        assert!(
            invalid(indexes::remove(&mut client, "shop", "items_lower_idx", true, true).await).contains("CASCADE"),
            "{label}"
        );
        assert!(exists(&scratch.client, "shop.items").await, "{label}");

        indexes::rename(&mut client, "shop", "items_lower_idx", "by lower label")
            .await
            .unwrap();

        assert!(
            indexdef("by lower label").await.is_some() && indexdef("items_lower_idx").await.is_none(),
            "{label}"
        );
        assert_eq!(
            code(indexes::rename(&mut client, "shop", "by lower label", "by label").await),
            "42P07",
            "{label}: the name is taken"
        );

        indexes::remove(&mut client, "shop", "by lower label", false, false)
            .await
            .unwrap();
        indexes::remove(&mut client, "shop", "by label", false, true)
            .await
            .unwrap();

        assert!(
            indexdef("by lower label").await.is_none() && indexdef("by label").await.is_none(),
            "{label}"
        );

        drop(client);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn constraints_are_added_validated_renamed_and_dropped() {
    for server in servers() {
        let scratch = Scratch::new(&server, "design_constraints").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let mut client = open(&scratch.params).await;
        let state = async |name: &str| -> Option<(String, bool)> {
            scratch
                .client
                .query_opt(
                    "SELECT contype::text, convalidated FROM pg_constraint WHERE conname = $1 AND connamespace = 'shop'::regnamespace",
                    &[&name],
                )
                .await
                .unwrap()
                .map(|row| (row.get(0), row.get(1)))
        };

        constraints::add(
            &mut client,
            "shop",
            "items",
            &NewConstraint {
                name: Some("items_pk".to_owned()),
                ..constraint(Definition::PrimaryKey {
                    columns: names(&["id"]),
                })
            },
        )
        .await
        .unwrap();
        constraints::add(
            &mut client,
            "shop",
            "items",
            &NewConstraint {
                name: Some("items_label".to_owned()),
                ..constraint(Definition::Unique {
                    columns: names(&["label"]),
                    nulls_not_distinct: true,
                })
            },
        )
        .await
        .unwrap();

        assert_eq!(state("items_pk").await, Some(("p".to_owned(), true)), "{label}");
        assert_eq!(state("items_label").await, Some(("u".to_owned(), true)), "{label}");

        // A check is added without looking at the rows, and validated once they comply.
        scratch.run("UPDATE shop.items SET price = -1 WHERE id = 1").await;

        constraints::add(
            &mut client,
            "shop",
            "items",
            &NewConstraint {
                name: Some("items_price".to_owned()),
                not_valid: true,
                ..constraint(Definition::Check {
                    expression: "price >= 0".to_owned(),
                })
            },
        )
        .await
        .unwrap();

        assert_eq!(state("items_price").await, Some(("c".to_owned(), false)), "{label}");
        assert_eq!(
            code(constraints::validate(&mut client, "shop", "items", "items_price").await),
            "23514",
            "{label}: a row breaks it"
        );

        scratch.run("UPDATE shop.items SET price = 1 WHERE id = 1").await;
        constraints::validate(&mut client, "shop", "items", "items_price")
            .await
            .unwrap();

        assert_eq!(state("items_price").await, Some(("c".to_owned(), true)), "{label}");

        // The same check, added validated, is refused while a row breaks it.
        assert_eq!(
            code(
                constraints::add(
                    &mut client,
                    "shop",
                    "items",
                    &constraint(Definition::Check {
                        expression: "price > 1.5".to_owned()
                    }),
                )
                .await
            ),
            "23514",
            "{label}"
        );

        // A foreign key, with what it does when its row goes.
        scratch
            .run("INSERT INTO shop.customers VALUES (1, 'a@example.com'), (2, 'b@example.com')")
            .await;
        scratch.run("ALTER TABLE shop.items ADD COLUMN customer_id int").await;
        scratch.run("UPDATE shop.items SET customer_id = id").await;

        constraints::add(
            &mut client,
            "shop",
            "items",
            &NewConstraint {
                name: Some("items_customer".to_owned()),
                ..constraint(Definition::Foreign {
                    columns: names(&["customer_id"]),
                    schema: "shop".to_owned(),
                    table: "customers".to_owned(),
                    referenced: names(&["id"]),
                    on_delete: Action::SetNull,
                    on_update: Action::Cascade,
                    deferrable: true,
                    initially_deferred: false,
                    full: false,
                })
            },
        )
        .await
        .unwrap();

        let (delete, update, deferrable): (String, String, bool) = {
            let row = scratch
                .client
                .query_one(
                    "SELECT confdeltype::text, confupdtype::text, condeferrable FROM pg_constraint WHERE conname = 'items_customer'",
                    &[],
                )
                .await
                .unwrap();

            (row.get(0), row.get(1), row.get(2))
        };

        assert_eq!(
            (delete.as_str(), update.as_str(), deferrable),
            ("n", "c", true),
            "{label}"
        );

        scratch.run("DELETE FROM shop.customers WHERE id = 2").await;

        let orphan: Option<i32> = scratch
            .client
            .query_one("SELECT customer_id FROM shop.items WHERE id = 2", &[])
            .await
            .unwrap()
            .get(0);

        assert_eq!(orphan, None, "{label}: ON DELETE SET NULL");

        // Refused: pointing at a column that is not unique, a primary key twice, rows that don't comply.
        assert_eq!(
            code(
                constraints::add(
                    &mut client,
                    "shop",
                    "items",
                    &constraint(Definition::Foreign {
                        columns: names(&["customer_id"]),
                        schema: "shop".to_owned(),
                        table: "customers".to_owned(),
                        referenced: names(&["email"]),
                        on_delete: Action::NoAction,
                        on_update: Action::NoAction,
                        deferrable: false,
                        initially_deferred: false,
                        full: false,
                    }),
                )
                .await
            ),
            "42830",
            "{label}"
        );
        assert_eq!(
            code(
                constraints::add(
                    &mut client,
                    "shop",
                    "items",
                    &constraint(Definition::PrimaryKey {
                        columns: names(&["label"])
                    }),
                )
                .await
            ),
            "42P16",
            "{label}"
        );

        // Renamed, and dropped: the key of a table others point at needs `cascade`.
        constraints::rename(&mut client, "shop", "items", "items_label", "items_label_unique")
            .await
            .unwrap();

        assert!(
            state("items_label").await.is_none() && state("items_label_unique").await.is_some(),
            "{label}"
        );
        assert_eq!(
            code(constraints::remove(&mut client, "shop", "customers", "customers_pkey", false).await),
            "2BP01",
            "{label}"
        );

        constraints::remove(&mut client, "shop", "customers", "customers_pkey", true)
            .await
            .unwrap();

        assert!(
            state("customers_pkey").await.is_none() && state("items_customer").await.is_none(),
            "{label}"
        );

        constraints::remove(&mut client, "shop", "items", "items_price", false)
            .await
            .unwrap();

        assert!(state("items_price").await.is_none(), "{label}");

        drop(client);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_that_cannot_get_its_lock_gives_up_instead_of_queueing_everyone() {
    for server in servers() {
        let scratch = Scratch::new(&server, "design_lock").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        // Another session is in the middle of a transaction that has read the table.
        let holder = open(&scratch.params).await;

        holder
            .batch_execute("BEGIN; SELECT count(*) FROM shop.items")
            .await
            .unwrap();

        let mut client = open(&scratch.params).await;
        let started = std::time::Instant::now();

        assert_eq!(
            code(columns::add(&mut client, "shop", "items", &column("late", "int")).await),
            "55P03",
            "{label}"
        );
        assert!(started.elapsed().as_secs() < 15, "{label}: it didn't wait for ever");

        holder.batch_execute("ROLLBACK").await.unwrap();
        columns::add(&mut client, "shop", "items", &column("late", "int"))
            .await
            .unwrap();

        assert_eq!(
            columns_of(&scratch.client, "items").await.last().unwrap().0,
            "late",
            "{label}"
        );

        drop(client);
        drop(holder);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_table_is_created_whole_or_not_at_all() {
    for server in servers() {
        let scratch = Scratch::new(&server, "design_tables").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let mut client = open(&scratch.params).await;
        let described = async |table: &str| {
            scratch
                .client
                .query(
                    "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), a.attnotnull, a.attidentity::text,
                            pg_get_expr(d.adbin, d.adrelid), col_description(a.attrelid, a.attnum)
                       FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
                      WHERE a.attrelid = to_regclass($1) AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum",
                    &[&table],
                )
                .await
                .unwrap()
        };

        // Names are quoted whatever they hold, types come from the catalog, comments are literals.
        let table = NewTable {
            name: "Fresh Table".to_owned(),
            columns: vec![
                NewColumn {
                    identity: Some(Identity::ByDefault),
                    ..column("id", "bigint")
                },
                NewColumn {
                    not_null: true,
                    comment: Some("where to write to them".to_owned()),
                    ..column("e-mail \"main\"", "varchar(120)")
                },
                NewColumn {
                    default: Some("now()".to_owned()),
                    ..column("created", "timestamptz")
                },
                column("mood", "shop.mood"),
            ],
            primary_key: names(&["id"]),
            comment: Some("it's new".to_owned()),
            partition_by: None,
        };

        tables::create(&mut client, "shop", &table).await.unwrap();

        let rows = described("shop.\"Fresh Table\"").await;
        // name, type, NOT NULL, identity, default, comment
        type Described = (String, String, bool, String, Option<String>, Option<String>);

        let found: Vec<Described> = rows
            .iter()
            .map(|row| (row.get(0), row.get(1), row.get(2), row.get(3), row.get(4), row.get(5)))
            .collect();

        assert_eq!(found[0].0, "id", "{label}");
        assert_eq!(found[0].1, "bigint", "{label}");
        assert!(
            found[0].2 && found[0].3 == "d",
            "{label}: the key can't be null, and the identity is by default"
        );
        assert_eq!(found[1].0, "e-mail \"main\"", "{label}");
        assert_eq!(found[1].1, "character varying(120)", "{label}");
        assert!(found[1].2, "{label}");
        assert_eq!(found[1].5.as_deref(), Some("where to write to them"), "{label}");
        assert_eq!(found[2].4.as_deref(), Some("now()"), "{label}");
        assert_eq!(found[3].1, "shop.mood", "{label}");

        let facts = scratch
            .client
            .query_one(
                "SELECT obj_description(to_regclass($1), 'pg_class'),
                        (SELECT count(*) FROM pg_constraint WHERE conrelid = to_regclass($1) AND contype = 'p')",
                &[&"shop.\"Fresh Table\""],
            )
            .await
            .unwrap();

        assert_eq!(
            facts.get::<_, Option<String>>(0).as_deref(),
            Some("it's new"),
            "{label}"
        );
        assert_eq!(facts.get::<_, i64>(1), 1, "{label}");

        // A key of two columns, in the order given.
        let pair = NewTable {
            name: "pair".to_owned(),
            columns: vec![column("a", "int"), column("b", "text")],
            primary_key: names(&["b", "a"]),
            ..NewTable::default()
        };

        tables::create(&mut client, "shop", &pair).await.unwrap();

        assert_eq!(
            scratch
                .client
                .query_one(
                    "SELECT pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid = 'shop.pair'::regclass AND contype = 'p'",
                    &[]
                )
                .await
                .unwrap()
                .get::<_, String>(0),
            "PRIMARY KEY (b, a)",
            "{label}"
        );

        // Refused, each leaving nothing behind and the other tables as they were.
        let attempt = |name: &str, columns: Vec<NewColumn>, key: &[&str]| NewTable {
            name: name.to_owned(),
            columns,
            primary_key: names(key),
            ..NewTable::default()
        };

        assert!(invalid(tables::create(&mut client, "shop", &attempt("bad", vec![], &[])).await).contains("column"));
        assert!(
            invalid(tables::create(&mut client, "shop", &attempt("bad", vec![column("a", "nope")], &[])).await)
                .contains("nope"),
            "{label}"
        );
        assert_eq!(
            code(
                tables::create(
                    &mut client,
                    "shop",
                    &attempt("bad", vec![column("a", "int); DROP TABLE shop.items; --")], &[])
                )
                .await
            ),
            "42601",
            "{label}"
        );
        assert!(
            invalid(tables::create(&mut client, "shop", &attempt("bad", vec![column("a", "int")], &["z"])).await)
                .contains("`z`"),
            "{label}"
        );
        assert!(
            invalid(tables::create(&mut client, "shop", &attempt("", vec![column("a", "int")], &[])).await)
                .contains("empty"),
            "{label}"
        );
        assert!(
            invalid(
                tables::create(
                    &mut client,
                    "shop",
                    &attempt(
                        "bad",
                        vec![NewColumn {
                            default: Some("1".to_owned()),
                            identity: Some(Identity::Always),
                            ..column("a", "int")
                        }],
                        &[]
                    )
                )
                .await
            )
            .contains("only one"),
            "{label}"
        );

        // A default is an expression, and no expression can bring a second command with it.
        let hostile = NewColumn {
            default: Some("1); DROP TABLE shop.items; --".to_owned()),
            ..column("a", "int")
        };

        assert_eq!(
            code(tables::create(&mut client, "shop", &attempt("bad", vec![hostile], &[])).await),
            "42601",
            "{label}"
        );
        assert_eq!(
            code(
                tables::create(
                    &mut client,
                    "shop",
                    &attempt("bad", vec![column("a", "int"), column("a", "text")], &[])
                )
                .await
            ),
            "42701",
            "{label}"
        );
        assert_eq!(
            code(tables::create(&mut client, "shop", &attempt("pair", vec![column("a", "int")], &[])).await),
            "42P07",
            "{label}"
        );
        assert_eq!(
            code(tables::create(&mut client, "nowhere", &attempt("bad", vec![column("a", "int")], &[])).await),
            "3F000",
            "{label}"
        );

        assert!(!exists(&scratch.client, "shop.bad").await, "{label}");
        assert!(exists(&scratch.client, "shop.items").await, "{label}");

        drop(client);
        scratch.finish().await;
    }
}
