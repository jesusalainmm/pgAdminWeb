mod common;

use std::time::Duration;

use pg_engine::monitor::{self, Outcome, Session, Signal};
use pg_engine::{Client, ConnectionParams, Error, Secret, connect};

use common::servers;

async fn open(params: &ConnectionParams) -> Client {
    connect(params).await.unwrap_or_else(|error| {
        panic!("{error}; start the servers with docker compose -f docker/compose.yml up -d --wait")
    })
}

/// Names that belong to one test of one run, so parallel tests and leftovers never collide.
fn name(test: &str) -> String {
    format!("pgweb_{test}_{}", std::process::id())
}

fn db_code(error: Error) -> String {
    match error {
        Error::Db(db) => db.code,
        other => panic!("expected a database error, got {other:?}"),
    }
}

async fn pid(client: &Client) -> i32 {
    client
        .query_one("SELECT pg_catalog.pg_backend_pid()", &[])
        .await
        .unwrap()
        .get(0)
}

/// Waits until the session `pid` satisfies `condition`, which the server reaches a moment after the client asks.
async fn session_when(client: &Client, pid: i32, condition: impl Fn(&Session) -> bool) -> Session {
    for _ in 0..200 {
        let found = monitor::sessions(client, false)
            .await
            .unwrap()
            .into_iter()
            .find(|session| session.pid == pid && condition(session));

        if let Some(session) = found {
            return session;
        }

        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    panic!("the session {pid} never got there");
}

#[tokio::test(flavor = "multi_thread")]
async fn shows_who_waits_for_whom_and_cancels_and_terminates() {
    for server in servers() {
        let watcher = open(&server.params).await;
        let holder = open(&server.params).await;
        let waiter = open(&server.params).await;
        let table = name("locks");

        watcher
            .batch_execute(&format!("DROP TABLE IF EXISTS {table}; CREATE TABLE {table} (id int)"))
            .await
            .unwrap();
        holder
            .batch_execute(&format!("BEGIN; LOCK TABLE {table} IN ACCESS EXCLUSIVE MODE"))
            .await
            .unwrap();

        let (holder_pid, waiter_pid, watcher_pid) = (pid(&holder).await, pid(&waiter).await, pid(&watcher).await);
        let statement = format!("SELECT * FROM {table} /* waiting */");
        let waiting = tokio::spawn(async move {
            let result = waiter.query(&statement, &[]).await.map_err(Error::from);

            (waiter, result.map(|rows| rows.len()))
        });
        let session = session_when(&watcher, waiter_pid, |session| !session.blocked_by.is_empty()).await;

        assert_eq!(session.blocked_by, [holder_pid], "{}", server.label);
        assert_eq!(session.state.as_deref(), Some("active"));
        assert_eq!(session.wait_type.as_deref(), Some("Lock"));
        assert_eq!(session.database.as_deref(), Some("postgres"));
        assert!(session.query.as_deref().is_some_and(|query| query.contains("waiting")));
        assert!(session.query_seconds.is_some_and(|seconds| seconds >= 0.0));
        assert!(!session.own);

        let sessions = monitor::sessions(&watcher, false).await.unwrap();
        let idle = sessions.iter().find(|session| session.pid == holder_pid).unwrap();

        assert_eq!(idle.state.as_deref(), Some("idle in transaction"));
        assert!(idle.transaction_seconds.is_some());
        assert!(sessions.iter().any(|session| session.pid == watcher_pid && session.own));
        assert!(
            sessions
                .iter()
                .all(|session| session.backend_type.as_deref() == Some("client backend"))
        );
        assert!(
            monitor::sessions(&watcher, true)
                .await
                .unwrap()
                .iter()
                .any(|session| session.backend_type.as_deref() == Some("checkpointer"))
        );

        let locks = monitor::locks(&watcher).await.unwrap();
        let pending = locks
            .locks
            .iter()
            .find(|lock| lock.pid == Some(waiter_pid) && !lock.granted)
            .unwrap();

        assert_eq!(pending.relation.as_deref(), Some(format!("public.{table}").as_str()));
        assert_eq!(pending.mode, "AccessShareLock");
        assert_eq!(pending.blocked_by, [holder_pid]);
        assert!(pending.waiting_seconds.is_some());
        assert!(!locks.truncated);
        assert!(
            !locks.locks.iter().any(|lock| lock.pid == Some(watcher_pid)),
            "its own reading is noise"
        );
        assert!(
            locks.locks[0].pid.is_some() && !locks.locks[0].granted,
            "what is waited for comes first"
        );

        let outcome = monitor::signal(&watcher, waiter_pid, Signal::Cancel).await.unwrap();

        assert_eq!(outcome, Outcome::Sent);

        let (waiter, result) = waiting.await.unwrap();

        assert_eq!(db_code(result.unwrap_err()), "57014", "{}", server.label);
        assert!(
            waiter.query_one("SELECT 1", &[]).await.is_ok(),
            "cancelling keeps the session"
        );
        assert_eq!(
            monitor::signal(&watcher, holder_pid, Signal::Terminate).await.unwrap(),
            Outcome::Sent
        );

        for _ in 0..200 {
            if monitor::signal(&watcher, holder_pid, Signal::Cancel).await.unwrap() == Outcome::Gone {
                break;
            }

            tokio::time::sleep(Duration::from_millis(25)).await;
        }

        assert_eq!(
            monitor::signal(&watcher, holder_pid, Signal::Terminate).await.unwrap(),
            Outcome::Gone
        );
        assert!(holder.query_one("SELECT 1", &[]).await.is_err());
        assert_eq!(
            monitor::signal(&watcher, watcher_pid, Signal::Terminate).await.unwrap(),
            Outcome::Own
        );
        assert!(watcher.query_one("SELECT 1", &[]).await.is_ok());

        watcher.batch_execute(&format!("DROP TABLE {table}")).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ordinary_role_sees_others_without_their_statements_and_cannot_signal_them() {
    for server in servers() {
        let admin = open(&server.params).await;
        let mut params = server.params.clone();

        params.user = "app_user".to_owned();
        params.password = Secret::new("app_user");

        let limited = open(&params).await;
        let admin_pid = pid(&admin).await;
        let sessions = monitor::sessions(&limited, false).await.unwrap();
        let other = sessions.iter().find(|session| session.pid == admin_pid).unwrap();

        assert_eq!(
            other.query.as_deref(),
            Some("<insufficient privilege>"),
            "{}",
            server.label
        );
        assert_eq!(other.state, None);
        assert!(sessions.iter().any(|session| session.own && session.state.is_some()));

        let refused = monitor::signal(&limited, admin_pid, Signal::Terminate).await;

        assert_eq!(db_code(refused.unwrap_err()), "42501", "{}", server.label);

        monitor::locks(&limited).await.unwrap();
        monitor::databases(&limited).await.unwrap();
        monitor::io(&limited).await.unwrap();
        monitor::server(&limited).await.unwrap();
        monitor::replication(&limited).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_the_statistics_of_every_version() {
    for server in servers() {
        let client = open(&server.params).await;
        let major = client.info().version.major();
        let databases = monitor::databases(&client).await.unwrap();
        let postgres = databases.iter().find(|database| database.name == "postgres").unwrap();

        assert!(postgres.connections >= 1 && postgres.commits > 0, "{}", server.label);
        assert!(postgres.blocks_hit > 0);

        let io = monitor::io(&client).await.unwrap();

        assert!(io.available);
        assert!(
            io.rows
                .iter()
                .any(|row| row.backend_type == "client backend" && row.hits.is_some_and(|hits| hits > 0)),
            "{}",
            server.label
        );
        assert!(
            io.rows
                .iter()
                .all(|row| row.reads.is_none_or(|reads| reads == 0) || row.read_bytes.is_some_and(|bytes| bytes > 0.0))
        );

        let stats = monitor::server(&client).await.unwrap();
        let checkpointer = stats.checkpointer.unwrap();

        assert_eq!(checkpointer.done.is_some(), major >= 18, "{}", server.label);
        assert!(stats.connections >= 1 && i64::from(stats.max_connections) >= stats.connections);
        assert!(stats.uptime_seconds > 0.0 && stats.started > 0.0 && !stats.standby);
        assert!(stats.wal.bytes >= 0.0);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn shows_what_a_replication_slot_keeps() {
    for server in servers() {
        let client = open(&server.params).await;
        let slot = name("slot");

        // Temporary: the server drops it with this connection, even if an assertion fails.
        client
            .query_one(
                "SELECT pg_catalog.pg_create_physical_replication_slot($1::text::name, true, true)::text",
                &[&slot],
            )
            .await
            .unwrap();
        client
            .batch_execute("SELECT pg_catalog.pg_logical_emit_message(true, 'pgweb', 'move the WAL')")
            .await
            .unwrap();

        let replication = monitor::replication(&client).await.unwrap();
        let found = replication.slots.iter().find(|entry| entry.name == slot).unwrap();

        assert_eq!(found.kind, "physical", "{}", server.label);
        assert!(found.temporary && found.active);
        assert_eq!(found.active_pid, Some(pid(&client).await));
        assert!(found.retained_bytes.is_some_and(|bytes| bytes >= 0.0));
        assert!(found.restart_lsn.is_some());
        assert!(found.invalidation_reason.is_none() && found.inactive_since.is_none());
        assert!(replication.standby.is_none());
        assert!(["replica", "logical"].contains(&replication.wal_level.as_str()));
    }
}
