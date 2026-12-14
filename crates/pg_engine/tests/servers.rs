mod common;

use std::sync::Arc;
use std::time::Duration;

use pg_engine::{ActiveConnection, Client, ConnectionParams, Error, Registry, Secret, Support, connect};

use common::servers;

async fn open(params: &ConnectionParams) -> Client {
    connect(params).await.unwrap_or_else(|error| {
        panic!("{error}; start the servers with docker compose -f docker/compose.yml up -d --wait")
    })
}

async fn flag(client: &Client, sql: &str) -> bool {
    client.query_one(sql, &[]).await.unwrap().get(0)
}

#[tokio::test(flavor = "multi_thread")]
async fn connects_and_reads_the_server_identity() {
    for server in servers() {
        let client = open(&server.params).await;
        let info = client.info();

        assert!(
            (17..=19).contains(&info.version.major()),
            "{}: {}",
            server.label,
            info.version
        );
        assert_eq!(info.support, Support::Full, "{}", server.label);
        assert_eq!(info.session_user, "postgres", "{}", server.label);
        assert_eq!(info.database, "postgres", "{}", server.label);
        assert!(info.is_superuser, "{}", server.label);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn capability_flags_match_the_real_catalog() {
    for server in servers() {
        let client = open(&server.params).await;
        let capabilities = client.info().capabilities;
        let label = &server.label;

        let checks = [
            (
                "stat_checkpointer",
                capabilities.stat_checkpointer,
                "SELECT to_regclass('pg_catalog.pg_stat_checkpointer') IS NOT NULL",
            ),
            (
                "wait_events",
                capabilities.wait_events,
                "SELECT to_regclass('pg_catalog.pg_wait_events') IS NOT NULL",
            ),
            (
                "async_io",
                capabilities.async_io,
                "SELECT to_regclass('pg_catalog.pg_aios') IS NOT NULL",
            ),
            (
                "maintain_privilege",
                capabilities.maintain_privilege,
                "SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_roles WHERE rolname = 'pg_maintain')",
            ),
            (
                "uuidv7",
                capabilities.uuidv7,
                "SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_proc WHERE proname = 'uuidv7')",
            ),
            (
                "not_enforced_constraints",
                capabilities.not_enforced_constraints,
                "SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_attribute WHERE attrelid = 'pg_catalog.pg_constraint'::regclass AND attname = 'conenforced')",
            ),
        ];

        for (name, expected, sql) in checks {
            assert_eq!(flag(&client, sql).await, expected, "{label}: {name}");
        }

        client
            .batch_execute("CREATE TEMP TABLE nn (a int NOT NULL)")
            .await
            .unwrap();
        let stored = flag(
            &client,
            "SELECT count(*) > 0 FROM pg_catalog.pg_constraint WHERE conrelid = 'nn'::regclass AND contype = 'n'",
        )
        .await;
        assert_eq!(
            stored, capabilities.not_null_constraints,
            "{label}: not_null_constraints"
        );

        let virtual_column = client
            .batch_execute("CREATE TEMP TABLE vg (a int, b int GENERATED ALWAYS AS (a * 2) VIRTUAL)")
            .await
            .is_ok();
        assert_eq!(
            virtual_column, capabilities.virtual_generated_columns,
            "{label}: virtual_generated_columns"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_is_reported_by_the_server_without_echoing_it() {
    for server in servers() {
        let mut params = server.params.clone();
        params.password = Secret::new("definitely-wrong");

        let error = connect(&params).await.unwrap_err();

        match &error {
            Error::Db(db) => assert_eq!(db.code, "28P01", "{}: {error}", server.label),
            other => panic!("{}: expected a database error, got {other:?}", server.label),
        }
        assert!(!error.to_string().contains("definitely-wrong"), "{}", server.label);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_database_is_reported() {
    for server in servers() {
        let error = connect(&server.params.with_database("no_such_database"))
            .await
            .unwrap_err();

        assert!(
            matches!(&error, Error::Db(db) if db.code == "3D000"),
            "{}: {error:?}",
            server.label
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_chosen_database_the_login_settles_on_one_it_can_enter() {
    for server in servers() {
        // Nobody named a database: the usual one is `postgres`.
        let active = ActiveConnection::open(server.params.clone()).await.unwrap();

        assert_eq!(active.default_database(), "postgres", "{}", server.label);

        // A first guess that doesn't exist is skipped; the next one is where the login lands.
        let active = ActiveConnection::open_among(
            server.params.clone(),
            vec!["no_such_database".to_owned(), "template1".to_owned()],
        )
        .await
        .unwrap();

        assert_eq!(active.default_database(), "template1", "{}", server.label);
        assert_eq!(active.client(None).await.unwrap().info().database, "template1");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_database_that_was_chosen_is_never_replaced_by_another() {
    for server in servers() {
        let mut params = server.params.clone();

        params.choose_database("no_such_database");

        let error = ActiveConnection::open(params).await.err().unwrap();

        assert!(
            matches!(&error, Error::Db(db) if db.code == "3D000"),
            "{}: {error:?}",
            server.label
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_is_not_retried_on_other_databases() {
    for server in servers() {
        let mut params = server.params.clone();

        params.password = Secret::new("definitely-wrong");

        let error = ActiveConnection::open(params).await.err().unwrap();

        assert!(
            matches!(&error, Error::Db(db) if db.code == "28P01"),
            "{}: {error:?}",
            server.label
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_regular_role_is_not_root_unless_it_belongs_to_a_root_role() {
    for server in servers() {
        let admin = open(&server.params).await;
        let role = format!("pgweb_root_{}", std::process::id());

        admin
            .batch_execute(&format!(
                "DROP ROLE IF EXISTS {role}; CREATE ROLE {role}; GRANT {role} TO app_user"
            ))
            .await
            .unwrap();

        let user = open(&ConnectionParams::new(
            server.params.host.clone(),
            server.params.port,
            "app_user",
            "app_user",
        ))
        .await;

        let is_root = user.is_root(&[]).await.unwrap();
        let via_role = user.is_root(std::slice::from_ref(&role)).await.unwrap();
        let unrelated = user.is_root(&["no_such_role".to_owned()]).await.unwrap();
        let superuser = admin.is_root(&[]).await.unwrap();

        admin.batch_execute(&format!("DROP ROLE {role}")).await.unwrap();

        assert!(!user.info().is_superuser, "{}", server.label);
        assert!(!is_root, "{}", server.label);
        assert!(via_role, "{}", server.label);
        assert!(!unrelated, "{}", server.label);
        assert!(superuser, "{}", server.label);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn session_options_are_applied_to_the_connection() {
    for server in servers() {
        let mut params = server.params.clone();
        params.session.read_only = true;
        params.session.statement_timeout = Some(Duration::from_secs(30));
        params.session.search_path = Some("pg_catalog, public".to_owned());

        let client = open(&params).await;
        let setting = |name: &'static str| {
            let client = &client;
            async move {
                client
                    .query_one(&format!("SHOW {name}"), &[])
                    .await
                    .unwrap()
                    .get::<_, String>(0)
            }
        };

        assert_eq!(setting("default_transaction_read_only").await, "on", "{}", server.label);
        assert_eq!(setting("statement_timeout").await, "30s", "{}", server.label);
        assert_eq!(setting("search_path").await, "pg_catalog, public", "{}", server.label);

        let write = client
            .batch_execute("CREATE TABLE public.pgweb_should_not_exist (a int)")
            .await
            .unwrap_err();
        assert_eq!(write.code().map(|code| code.code()), Some("25006"), "{}", server.label);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_stops_a_running_statement() {
    for server in servers() {
        let client = Arc::new(open(&server.params).await);

        let running = {
            let client = Arc::clone(&client);
            tokio::spawn(async move { client.simple_query("SELECT pg_sleep(30)").await })
        };

        tokio::time::sleep(Duration::from_millis(300)).await;
        client.cancel().await.unwrap();

        let result = tokio::time::timeout(Duration::from_secs(5), running)
            .await
            .unwrap_or_else(|_| panic!("{}: the statement kept running after cancel", server.label))
            .unwrap();

        let error = Error::from(result.unwrap_err());
        assert!(
            matches!(&error, Error::Db(db) if db.code == "57014"),
            "{}: {error:?}",
            server.label
        );

        assert!(
            client.simple_query("SELECT 1").await.is_ok(),
            "{}: the connection survives a cancel",
            server.label
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_registry_keeps_one_connection_per_session_and_a_pool_per_database() {
    for server in servers() {
        let registry = Registry::default();

        let first = registry.set(
            "session-1",
            ActiveConnection::open(server.params.clone()).await.unwrap(),
        );
        assert_eq!(first.info().session_user, "postgres");
        assert_eq!(first.default_database(), "postgres");

        let other = first.client(Some("app_db")).await.unwrap();
        let database: String = other
            .query_one("SELECT current_database()::text", &[])
            .await
            .unwrap()
            .get(0);
        assert_eq!(database, "app_db", "{}", server.label);
        drop(other);

        let second = registry.set(
            "session-1",
            ActiveConnection::open(server.params.clone()).await.unwrap(),
        );
        assert_eq!(registry.len(), 1, "{}", server.label);
        assert!(
            first.client(None).await.is_err(),
            "{}: replacing a connection closes the old one",
            server.label
        );
        assert!(second.client(None).await.is_ok(), "{}", server.label);

        assert_eq!(registry.reap_idle(Duration::from_secs(3600)), 0, "{}", server.label);
        assert_eq!(registry.reap_idle(Duration::ZERO), 1, "{}", server.label);
        assert!(registry.get("session-1").is_none(), "{}", server.label);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn unused_connections_are_closed_and_opened_again_when_needed() {
    for server in servers() {
        let active = ActiveConnection::open(server.params.clone()).await.unwrap();
        let in_use = active.client(Some("app_db")).await.unwrap();

        assert_eq!(active.trim(Duration::from_secs(3600)), 0, "{}", server.label);
        // The one a request holds is left alone; the one `open` kept in the pool goes.
        assert_eq!(active.trim(Duration::ZERO), 1, "{}", server.label);
        assert!(in_use.simple_query("SELECT 1").await.is_ok(), "{}", server.label);

        drop(in_use);
        assert_eq!(active.trim(Duration::ZERO), 1, "{}", server.label);
        assert!(active.client(None).await.is_ok(), "{}", server.label);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pool_serves_several_requests_at_once() {
    for server in servers() {
        let connection = Arc::new(ActiveConnection::open(server.params.clone()).await.unwrap());

        let mut requests = Vec::new();
        for _ in 0..4 {
            let connection = Arc::clone(&connection);
            requests.push(tokio::spawn(async move {
                let client = connection.client(None).await.unwrap();
                client.simple_query("SELECT pg_sleep(0.2)").await.unwrap();
            }));
        }

        let started = std::time::Instant::now();
        for request in requests {
            request.await.unwrap();
        }

        assert!(
            started.elapsed() < Duration::from_millis(700),
            "{}: requests ran one after another",
            server.label
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_tls_on_the_server_require_fails_and_prefer_and_allow_do_not() {
    for server in servers() {
        if flag(&open(&server.params).await, "SELECT current_setting('ssl') = 'on'").await {
            continue;
        }

        let try_mode = |mode: &str| {
            let mut params = server.params.clone();
            params.ssl.mode = mode.parse().unwrap();
            async move { connect(&params).await }
        };

        assert!(try_mode("require").await.is_err(), "{}", server.label);

        for mode in ["prefer", "allow", "disable"] {
            let client = try_mode(mode)
                .await
                .unwrap_or_else(|error| panic!("{}: {mode}: {error}", server.label));
            assert!(!client.info().ssl, "{}: {mode}", server.label);
        }
    }
}
