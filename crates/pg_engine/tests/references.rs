mod common;

use pg_engine::Secret;
use pg_engine::browse;
use pg_engine::references::{self, LIST_WHOLE, Lookup};

use common::{Scratch, code, open, servers};

const SCHEMA: &str = "
    CREATE SCHEMA shop;
    CREATE TABLE shop.regions (id int PRIMARY KEY, created date, name text, code text);
    INSERT INTO shop.regions VALUES
        (1, '2026-01-01', 'North', 'N'), (2, '2026-01-01', 'South', 'S'),
        (3, '2026-01-01', 'East', 'E'), (4, '2026-01-01', NULL, 'W');
    CREATE TABLE shop.cities (id int PRIMARY KEY, name text);
    INSERT INTO shop.cities SELECT g, 'City ' || lpad(g::text, 2, '0') FROM generate_series(1, 25) g;
    INSERT INTO shop.cities VALUES (100, 'Rio 100%'), (101, 'Under_score');
    CREATE TABLE shop.countries (iso text PRIMARY KEY, label text);
    INSERT INTO shop.countries VALUES ('AR', 'Argentina'), ('BR', 'Brasil');
    CREATE TABLE shop.bare (id int PRIMARY KEY);
    INSERT INTO shop.bare VALUES (1), (2);
    CREATE TABLE shop.pairs (a int, b text, PRIMARY KEY (a, b));
    CREATE TABLE shop.full (id int PRIMARY KEY, name text);
    INSERT INTO shop.full SELECT g, 'Item ' || g FROM generate_series(1, 10) g;
    CREATE TABLE shop.visits (
        id serial PRIMARY KEY,
        region_id int REFERENCES shop.regions (id),
        city_id int REFERENCES shop.cities (id),
        country text REFERENCES shop.countries (iso),
        bare_id int REFERENCES shop.bare (id),
        full_id int REFERENCES shop.full (id),
        a int, b text,
        note text,
        FOREIGN KEY (a, b) REFERENCES shop.pairs (a, b));";

fn values(choices: &references::Choices) -> Vec<&str> {
    choices.items.iter().map(|item| item.value.as_str()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_small_table_is_listed_whole_with_what_each_value_stands_for() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "refs_small").await;

        scratch.run(SCHEMA).await;

        let visits = browse::describe(&scratch.client, "shop", "visits")
            .await
            .unwrap()
            .unwrap();
        let regions = references::choices(&mut scratch.client, &visits, "region_id", &Lookup::default())
            .await
            .unwrap()
            .unwrap();
        let label = &server.label;

        assert_eq!(regions.target, "shop.regions", "{label}");
        // The first text column after the key, not the date between them.
        assert_eq!(regions.label_column.as_deref(), Some("name"), "{label}");
        assert!(regions.complete && !regions.has_more, "{label}");
        // By description, and the one without a description last.
        assert_eq!(values(&regions), ["3", "1", "2", "4"], "{label}");
        assert_eq!(regions.items[0].label.as_deref(), Some("East"), "{label}");
        assert_eq!(regions.items[3].label, None, "{label}");

        // Exactly ten is still a small table.
        let exactly = references::choices(&mut scratch.client, &visits, "full_id", &Lookup::default())
            .await
            .unwrap()
            .unwrap();

        assert!(exactly.complete && !exactly.has_more, "{label}");
        assert_eq!(exactly.items.len(), LIST_WHOLE, "{label}");

        // Text keys are listed as the text they are.
        let countries = references::choices(&mut scratch.client, &visits, "country", &Lookup::default())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(values(&countries), ["AR", "BR"], "{label}");
        assert_eq!(countries.items[1].label.as_deref(), Some("Brasil"), "{label}");

        // A target with nothing but its key has nothing to say next to it.
        let bare = references::choices(&mut scratch.client, &visits, "bare_id", &Lookup::default())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(bare.label_column, None, "{label}");
        assert_eq!(values(&bare), ["1", "2"], "{label}");
        assert_eq!(bare.items[0].label, None, "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_table_is_never_listed_whole_and_is_searched_instead() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "refs_large").await;

        scratch.run(SCHEMA).await;

        let visits = browse::describe(&scratch.client, "shop", "visits")
            .await
            .unwrap()
            .unwrap();
        let label = &server.label;
        let first = references::choices(&mut scratch.client, &visits, "city_id", &Lookup::default())
            .await
            .unwrap()
            .unwrap();

        assert!(first.items.is_empty() && first.has_more && !first.complete, "{label}");
        assert_eq!(first.label_column.as_deref(), Some("name"), "{label}");

        // The value the cell holds is described even though the list isn't brought.
        let current = references::choices(
            &mut scratch.client,
            &visits,
            "city_id",
            &Lookup {
                current: Some("7"),
                ..Lookup::default()
            },
        )
        .await
        .unwrap()
        .unwrap();
        let held = current.current.expect("the current value");

        assert_eq!(
            (held.value.as_str(), held.label.as_deref()),
            ("7", Some("City 07")),
            "{label}"
        );
        assert!(current.items.is_empty(), "{label}");

        // Typing narrows it: by description, and by key.
        let by_name = references::choices(
            &mut scratch.client,
            &visits,
            "city_id",
            &Lookup {
                filter: Some("city 2"),
                ..Lookup::default()
            },
        )
        .await
        .unwrap()
        .unwrap();

        assert_eq!(
            values(&by_name),
            ["20", "21", "22", "23", "24", "25"],
            "{label}: {by_name:?}"
        );
        assert!(!by_name.has_more && !by_name.complete, "{label}");

        // The key typed in full comes first, though it doesn't sort first.
        let by_key = references::choices(
            &mut scratch.client,
            &visits,
            "city_id",
            &Lookup {
                filter: Some("10"),
                ..Lookup::default()
            },
        )
        .await
        .unwrap()
        .unwrap();

        assert_eq!(by_key.items[0].value, "10", "{label}");
        assert!(values(&by_key).contains(&"100"), "{label}");

        // More matches than fit: ten, and a sign that there are more.
        let many = references::choices(
            &mut scratch.client,
            &visits,
            "city_id",
            &Lookup {
                filter: Some("city"),
                ..Lookup::default()
            },
        )
        .await
        .unwrap()
        .unwrap();

        assert_eq!(many.items.len(), LIST_WHOLE, "{label}");
        assert!(many.has_more, "{label}");

        // What is typed is text to find, not a pattern.
        for (typed, expected) in [("%", "100"), ("100%", "100"), ("_", "101"), ("\\", "")] {
            let found = references::choices(
                &mut scratch.client,
                &visits,
                "city_id",
                &Lookup {
                    filter: Some(typed),
                    ..Lookup::default()
                },
            )
            .await
            .unwrap()
            .unwrap();
            let expected: Vec<&str> = expected.split(',').filter(|value| !value.is_empty()).collect();

            assert_eq!(values(&found), expected, "{label}: {typed:?}");
        }

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_typed_value_is_checked_against_the_table_it_points_at() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "refs_exact").await;

        scratch.run(SCHEMA).await;

        let visits = browse::describe(&scratch.client, "shop", "visits")
            .await
            .unwrap()
            .unwrap();
        let label = &server.label;

        async fn ask(
            client: &mut pg_engine::Client,
            visits: &browse::Table,
            column: &str,
            exact: &str,
        ) -> Option<references::Choice> {
            references::choices(
                client,
                visits,
                column,
                &Lookup {
                    exact: Some(exact),
                    ..Lookup::default()
                },
            )
            .await
            .unwrap()
            .unwrap()
            .found
        }

        let found = ask(&mut scratch.client, &visits, "city_id", "13")
            .await
            .expect("13 exists");

        assert_eq!(
            (found.value.as_str(), found.label.as_deref()),
            ("13", Some("City 13")),
            "{label}"
        );
        // Also in a table that isn't listed whole, and in one that is.
        assert!(
            ask(&mut scratch.client, &visits, "region_id", "2").await.is_some(),
            "{label}"
        );
        assert!(
            ask(&mut scratch.client, &visits, "country", "BR").await.is_some(),
            "{label}"
        );

        // A value the table doesn't have, or one the type can't even read, is simply not there.
        for typed in [
            "999",
            "0",
            "abc",
            "1.5",
            "",
            "99999999999999999999",
            "1; DROP TABLE shop.cities",
        ] {
            assert!(
                ask(&mut scratch.client, &visits, "city_id", typed).await.is_none(),
                "{label}: {typed:?}"
            );
        }

        // Text keys are compared as they are typed.
        assert!(
            ask(&mut scratch.client, &visits, "country", "br").await.is_none(),
            "{label}"
        );
        assert!(
            ask(&mut scratch.client, &visits, "country", "AR' OR '1'='1")
                .await
                .is_none(),
            "{label}"
        );

        // Looking doesn't hurt the table.
        let count: i64 = scratch
            .client
            .query_one("SELECT count(*) FROM shop.cities", &[])
            .await
            .unwrap()
            .get(0);

        assert_eq!(count, 27, "{label}");

        // Too long to be a value at all.
        let long = "9".repeat(5000);
        let too_long = references::choices(
            &mut scratch.client,
            &visits,
            "city_id",
            &Lookup {
                exact: Some(&long),
                ..Lookup::default()
            },
        )
        .await;

        assert!(
            matches!(too_long, Err(pg_engine::Error::Invalid(_))),
            "{label}: {too_long:?}"
        );

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_column_that_is_a_foreign_key_by_itself_has_choices() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "refs_none").await;

        scratch.run(SCHEMA).await;

        let visits = browse::describe(&scratch.client, "shop", "visits")
            .await
            .unwrap()
            .unwrap();
        let label = &server.label;

        // Part of a key of two columns: one value alone can't be chosen.
        for column in ["a", "b", "note", "id", "missing"] {
            let none = references::choices(&mut scratch.client, &visits, column, &Lookup::default())
                .await
                .unwrap();

            assert!(none.is_none(), "{label}: {column}");
        }

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_target_the_user_cannot_read_is_an_error_and_not_an_empty_list() {
    for server in servers() {
        let scratch = Scratch::new(&server, "refs_denied").await;

        scratch.run(SCHEMA).await;
        scratch
            .run("REVOKE ALL ON SCHEMA shop FROM PUBLIC; REVOKE ALL ON ALL TABLES IN SCHEMA shop FROM PUBLIC")
            .await;

        let visits = browse::describe(&scratch.client, "shop", "visits")
            .await
            .unwrap()
            .unwrap();
        let mut params = scratch.params.clone();

        params.user = "app_user".to_owned();
        params.password = Secret::new("app_user");

        let mut user = open(&params).await;
        let denied = references::choices(&mut user, &visits, "region_id", &Lookup::default()).await;

        assert_eq!(code(denied), "42501", "{}", server.label);

        scratch.finish().await;
    }
}
