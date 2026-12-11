mod common;

use pg_engine::catalog::{self, Kind};
use pg_engine::{ActiveConnection, Client, connect};

use common::servers;

async fn open(params: &pg_engine::ConnectionParams) -> Client {
    connect(params).await.unwrap_or_else(|error| {
        panic!("{error}; start the servers with docker compose -f docker/compose.yml up -d --wait")
    })
}

/// A schema of its own per test run, so parallel tests and leftovers never collide.
fn schema_name(test: &str) -> String {
    format!("pgweb_{test}_{}", std::process::id())
}

async fn count(client: &Client, schema: &str, kind: Kind) -> i64 {
    catalog::counts(client, schema)
        .await
        .unwrap()
        .into_iter()
        .find(|entry| entry.kind == kind)
        .unwrap()
        .count
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_databases_without_templates() {
    for server in servers() {
        let client = open(&server.params).await;
        let databases = catalog::databases(&client).await.unwrap();

        assert!(databases.contains(&"postgres".to_owned()), "{}", server.label);
        assert!(
            !databases.iter().any(|name| name.starts_with("template")),
            "{}",
            server.label
        );
        assert!(catalog::database_exists(&client, "postgres").await.unwrap());
        assert!(!catalog::database_exists(&client, "template0").await.unwrap());
        assert!(!catalog::database_exists(&client, "does_not_exist").await.unwrap());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_schemas_with_the_system_ones_last() {
    for server in servers() {
        let client = open(&server.params).await;
        let schemas = catalog::schemas(&client).await.unwrap();
        let names: Vec<&str> = schemas.iter().map(|schema| schema.name.as_str()).collect();

        assert!(names.contains(&"public"), "{}", server.label);
        assert!(
            !names.iter().any(|name| name.starts_with("pg_toast")),
            "{}",
            server.label
        );

        let first_system = schemas.iter().position(|schema| schema.system).unwrap();

        assert!(
            schemas[first_system..].iter().all(|schema| schema.system),
            "{}",
            server.label
        );
        assert!(catalog::schema_exists(&client, "public").await.unwrap());
        assert!(!catalog::schema_exists(&client, "nope").await.unwrap());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn counts_and_pages_every_kind_of_object() {
    for server in servers() {
        let client = open(&server.params).await;
        let schema = schema_name("counts");

        client
            .batch_execute(&format!(
                r#"DROP SCHEMA IF EXISTS "{schema}" CASCADE;
                   CREATE SCHEMA "{schema}";
                   CREATE TABLE "{schema}".users (id int PRIMARY KEY, name text);
                   CREATE TABLE "{schema}".user_roles (id int);
                   CREATE TABLE "{schema}".events (at date) PARTITION BY RANGE (at);
                   CREATE VIEW "{schema}".active_users AS SELECT * FROM "{schema}".users;
                   CREATE MATERIALIZED VIEW "{schema}".totals AS SELECT count(*) FROM "{schema}".users;
                   CREATE SEQUENCE "{schema}".ticket_seq;
                   CREATE FUNCTION "{schema}".twice(int) RETURNS int LANGUAGE sql AS 'SELECT $1 * 2';
                   CREATE FUNCTION "{schema}".twice(text) RETURNS text LANGUAGE sql AS 'SELECT $1 || $1';
                   CREATE PROCEDURE "{schema}".cleanup() LANGUAGE sql AS '';
                   CREATE TYPE "{schema}".mood AS ENUM ('ok', 'bad');
                   CREATE DOMAIN "{schema}".positive AS int CHECK (VALUE > 0);"#
            ))
            .await
            .unwrap();

        let label = &server.label;
        let expected = [
            (Kind::Tables, 3),
            (Kind::Views, 1),
            (Kind::MaterializedViews, 1),
            (Kind::ForeignTables, 0),
            // Only the one declared: a table's own `id` column doesn't count, and no serial was used.
            (Kind::Sequences, 1),
            (Kind::Functions, 2),
            (Kind::Procedures, 1),
            (Kind::Types, 1),
            (Kind::Domains, 1),
        ];

        for (kind, number) in expected {
            assert_eq!(count(&client, &schema, kind).await, number, "{label}: {kind:?}");
        }

        // Pages know the total, and filtering treats the text literally.
        let page = catalog::objects(&client, &schema, Kind::Tables, None, 0, 2)
            .await
            .unwrap();

        assert_eq!(page.total, 3, "{label}");
        assert_eq!(page.items.len(), 2, "{label}");
        assert_eq!(page.items[0].name, "events", "{label}");

        let rest = catalog::objects(&client, &schema, Kind::Tables, None, 2, 2)
            .await
            .unwrap();

        assert_eq!(rest.items.len(), 1, "{label}");

        let filtered = catalog::objects(&client, &schema, Kind::Tables, Some("USER"), 0, 10)
            .await
            .unwrap();

        assert_eq!(filtered.total, 2, "{label}");

        let wildcard = catalog::objects(&client, &schema, Kind::Tables, Some("_"), 0, 10)
            .await
            .unwrap();

        assert_eq!(
            wildcard.total, 1,
            "{label}: `_` must match only a literal underscore (user_roles)"
        );

        // Overloads are told apart by their arguments.
        let functions = catalog::objects(&client, &schema, Kind::Functions, None, 0, 10)
            .await
            .unwrap();
        let signatures: Vec<_> = functions
            .items
            .iter()
            .map(|entry| (entry.name.as_str(), entry.detail.as_deref().unwrap()))
            .collect();

        assert_eq!(signatures, [("twice", "integer"), ("twice", "text")], "{label}");

        let relation = catalog::relation(&client, &schema, "users").await.unwrap().unwrap();

        assert_eq!(relation.kind, Kind::Tables);
        assert_eq!(relation.owner, "postgres");

        let view = catalog::relation(&client, &schema, "active_users")
            .await
            .unwrap()
            .unwrap();

        assert_eq!(view.kind, Kind::Views);
        assert!(catalog::relation(&client, &schema, "missing").await.unwrap().is_none());

        client
            .batch_execute(&format!(r#"DROP SCHEMA "{schema}" CASCADE"#))
            .await
            .unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_user_without_privileges_does_not_see_other_schemas() {
    for server in servers() {
        let admin = open(&server.params).await;
        let schema = schema_name("private");

        admin
            .batch_execute(&format!(
                r#"DROP SCHEMA IF EXISTS "{schema}" CASCADE; CREATE SCHEMA "{schema}";
                   REVOKE ALL ON SCHEMA "{schema}" FROM PUBLIC"#
            ))
            .await
            .unwrap();

        let mut params = server.params.clone();

        params.user = "app_user".to_owned();
        params.password = pg_engine::Secret::new("app_user");

        let user = open(&params).await;

        assert!(
            !catalog::schema_exists(&user, &schema).await.unwrap(),
            "{}",
            server.label
        );
        assert!(
            catalog::schema_exists(&admin, &schema).await.unwrap(),
            "{}",
            server.label
        );

        admin
            .batch_execute(&format!(r#"DROP SCHEMA "{schema}" CASCADE"#))
            .await
            .unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_few_databases_keep_a_pool_open() {
    let server = servers().remove(0);
    let admin = open(&server.params).await;
    let names: Vec<String> = (0..14)
        .map(|n| format!("pgweb_pools_{}_{n}", std::process::id()))
        .collect();

    for name in &names {
        admin
            .batch_execute(&format!(r#"CREATE DATABASE "{name}""#))
            .await
            .unwrap();
    }

    let active = ActiveConnection::open(server.params.clone()).await.unwrap();

    // Visiting more databases than the cap still works: the least recently used pools are closed and rebuilt.
    for name in names.iter().chain(names.iter()) {
        let client = active.client(Some(name)).await.unwrap();

        assert_eq!(client.info().database, *name);
    }

    // The login's own database is never the one evicted.
    assert_eq!(active.client(None).await.unwrap().info().database, "postgres");

    active.close();

    for name in &names {
        admin
            .batch_execute(&format!(r#"DROP DATABASE "{name}" WITH (FORCE)"#))
            .await
            .unwrap();
    }
}
