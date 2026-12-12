mod common;

use std::sync::Arc;
use std::time::Duration;

use pg_engine::sql::{CellChange, Changed, EditorSession, Limits, Report, TransactionState, completion};
use pg_engine::{ActiveConnection, Error};

use common::{Scratch, servers};

fn limits(rows: usize) -> Limits {
    Limits {
        rows,
        timeout: Some(Duration::from_secs(20)),
    }
}

async fn run(session: &EditorSession, script: &str) -> Report {
    session
        .run(script, limits(100))
        .await
        .unwrap_or_else(|error| panic!("{script}\n{error:?}"))
        .expect("the tab was free")
}

/// Runs a script that must work whole.
async fn succeed(session: &EditorSession, script: &str) -> Report {
    let report = run(session, script).await;

    for result in &report.results {
        assert!(result.error.is_none(), "{script}\n{:?}", result.error);
    }

    assert_eq!(report.skipped, 0, "{script}");

    report
}

fn cells(report: &Report, result: usize) -> Vec<Vec<Option<&str>>> {
    report.results[result]
        .rows
        .iter()
        .map(|row| row.iter().map(Option::as_deref).collect())
        .collect()
}

/// The first value of the last statement's first row.
async fn value(session: &EditorSession, script: &str) -> String {
    let report = succeed(session, script).await;

    report.results.last().unwrap().rows[0][0].clone().unwrap_or_default()
}

/// Waits until a backend of this database is inside `pg_sleep`. A query is read through a cursor,
/// so what `pg_stat_activity` shows is the `FETCH`, and only the wait says what it is doing.
async fn sleeping(scratch: &Scratch) {
    for _ in 0..200 {
        let waiting: i64 = scratch
            .admin
            .query_one(
                "SELECT count(*) FROM pg_stat_activity WHERE datname = $1 AND wait_event = 'PgSleep'",
                &[&scratch.name],
            )
            .await
            .unwrap()
            .get(0);

        if waiting > 0 {
            return;
        }

        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    panic!("the statement never started");
}

fn code(report: &Report) -> &str {
    &report.results.last().unwrap().error.as_ref().expect("an error").code
}

#[tokio::test(flavor = "multi_thread")]
async fn each_statement_has_its_own_result_with_what_the_server_said() {
    for server in servers() {
        let scratch = Scratch::new(&server, "sql_results").await;
        let session = EditorSession::open(&scratch.params).await.unwrap();
        let label = &server.label;
        let report = succeed(
            &session,
            "CREATE TABLE t (id int PRIMARY KEY, name text, tags text[]);
             INSERT INTO t VALUES (1, 'uno', '{a,b}'), (2, NULL, NULL);
             SELECT * FROM t ORDER BY id;
             DO $$ BEGIN RAISE NOTICE 'hola %', 1; END $$;
             UPDATE t SET name = 'dos' WHERE id = 2;
             INSERT INTO t VALUES (3, 'tres') RETURNING id, name;
             SHOW application_name",
        )
        .await;
        let results = &report.results;

        assert_eq!(results.len(), 7, "{label}");
        assert_eq!(report.transaction, TransactionState::Idle, "{label}");
        assert_eq!(results[0].verb, "CREATE", "{label}");
        assert_eq!((results[0].affected, results[0].columns.len()), (None, 0), "{label}");
        assert_eq!(results[1].affected, Some(2), "{label}");

        let select = &results[2];
        let columns: Vec<(&str, Option<&str>)> = select
            .columns
            .iter()
            .map(|column| (column.name.as_str(), column.data_type.as_deref()))
            .collect();

        assert_eq!(
            columns,
            [("id", Some("int4")), ("name", Some("text")), ("tags", Some("text[]"))],
            "{label}"
        );
        assert_eq!(
            cells(&report, 2),
            [vec![Some("1"), Some("uno"), Some("{a,b}")], vec![Some("2"), None, None]],
            "{label}"
        );
        assert!(!select.has_more, "{label}");

        assert_eq!(results[3].notices.len(), 1, "{label}");
        assert_eq!(results[3].notices[0].message, "hola 1", "{label}");
        assert_eq!(results[3].notices[0].severity, "NOTICE", "{label}");
        assert_eq!(results[4].affected, Some(1), "{label}");
        assert_eq!(cells(&report, 5), [vec![Some("3"), Some("tres")]], "{label}");
        assert_eq!(results[5].columns[1].name, "name", "{label}");
        // The session is the person's own, and says so in `pg_stat_activity`.
        assert_eq!(results[6].rows.len(), 1, "{label}");

        // Statements that can't run inside a transaction run alone.
        succeed(&session, "VACUUM t; CREATE INDEX CONCURRENTLY t_name ON t (name)").await;
        // A function body with `;` and no quotes is one statement.
        let report = succeed(
            &session,
            "CREATE FUNCTION two() RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT 1; SELECT 2; END; SELECT two()",
        )
        .await;

        assert_eq!(cells(&report, 1), [vec![Some("2")]], "{label}");

        drop(session);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_error_stops_the_script_and_points_at_its_place() {
    for server in servers() {
        let scratch = Scratch::new(&server, "sql_errors").await;
        let session = EditorSession::open(&scratch.params).await.unwrap();
        let label = &server.label;

        scratch.run("CREATE TABLE t (id int)").await;

        // The position counts characters from the start of the script, for a plain statement and for a query.
        for script in [
            "SELECT 'ñandú';\nINSERT INTO t VALUES (nope);\nSELECT 3",
            "SELECT 'ñandú';\nSELECT id, nope FROM t;\nSELECT 3",
        ] {
            let report = run(&session, script).await;
            let error = report.results[1].error.as_ref().expect("an error");
            let before = script.split("nope").next().unwrap().chars().count();

            assert_eq!(error.code, "42703", "{label}: {script}");
            assert_eq!(
                error.position.map(|position| position as usize - 1),
                Some(before),
                "{label}: {script}"
            );
            assert_eq!(report.results.len(), 2, "{label}");
            assert_eq!(report.skipped, 1, "{label}");
            assert_eq!(report.transaction, TransactionState::Idle, "{label}");
        }

        // Nothing runs when the script holds what the editor can't carry.
        let refused = session.run("INSERT INTO t VALUES (1); \\dt", limits(10)).await;

        assert!(matches!(refused, Err(Error::Invalid(_))), "{label}: {refused:?}");
        assert_eq!(value(&session, "SELECT count(*) FROM t").await, "0", "{label}");

        drop(session);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transaction_stays_open_between_runs_until_it_is_ended() {
    for server in servers() {
        let scratch = Scratch::new(&server, "sql_tx").await;
        let session = EditorSession::open(&scratch.params).await.unwrap();
        let label = &server.label;

        scratch.run("CREATE TABLE t (id int PRIMARY KEY)").await;

        let report = succeed(&session, "BEGIN; INSERT INTO t VALUES (1)").await;

        assert_eq!(report.transaction, TransactionState::Active, "{label}");
        // Seen by the tab and by nobody else.
        assert_eq!(value(&session, "SELECT count(*) FROM t").await, "1", "{label}");

        let outside: i64 = scratch
            .client
            .query_one("SELECT count(*) FROM t", &[])
            .await
            .unwrap()
            .get(0);

        assert_eq!(outside, 0, "{label}");

        // A failed query leaves it useless until rolled back, or back to a savepoint.
        succeed(&session, "SAVEPOINT here").await;

        let report = run(&session, "SELECT 1/0").await;

        assert_eq!(code(&report), "22012", "{label}");
        assert_eq!(report.transaction, TransactionState::Failed, "{label}");
        assert_eq!(code(&run(&session, "SELECT 1").await), "25P02", "{label}");

        let report = succeed(&session, "ROLLBACK TO SAVEPOINT here").await;

        assert_eq!(report.transaction, TransactionState::Active, "{label}");

        let report = succeed(&session, "COMMIT").await;

        assert_eq!(report.transaction, TransactionState::Idle, "{label}");

        // And one that is undone leaves nothing.
        let report = succeed(&session, "BEGIN; INSERT INTO t VALUES (2); ROLLBACK").await;

        assert_eq!(report.transaction, TransactionState::Idle, "{label}");
        assert_eq!(value(&session, "SELECT count(*) FROM t").await, "1", "{label}");

        drop(session);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_result_is_cut_but_what_it_calls_runs_for_every_row() {
    for server in servers() {
        let scratch = Scratch::new(&server, "sql_limits").await;
        let session = EditorSession::open(&scratch.params).await.unwrap();
        let label = &server.label;

        scratch
            .run(
                "CREATE TABLE t AS SELECT g AS id FROM generate_series(1, 500) g;
                 CREATE TABLE calls (id int);
                 CREATE FUNCTION note(i int) RETURNS int LANGUAGE sql AS 'INSERT INTO calls VALUES (i); SELECT i';",
            )
            .await;

        let report = session
            .run("SELECT note(id) FROM t", limits(10))
            .await
            .unwrap()
            .unwrap();
        let result = &report.results[0];

        assert_eq!(result.rows.len(), 10, "{label}");
        assert!(result.has_more, "{label}");
        assert_eq!(result.total, Some(500), "{label}");
        assert_eq!(value(&session, "SELECT count(*) FROM calls").await, "500", "{label}");

        // Without a call to make there is nothing to finish, and the rest is not read.
        let report = session.run("SELECT * FROM t", limits(10)).await.unwrap().unwrap();

        assert_eq!(report.results[0].rows.len(), 10, "{label}");
        assert!(report.results[0].has_more, "{label}");
        assert_eq!(report.results[0].total, None, "{label}");

        // A statement that writes and returns rows counts them all.
        let report = session
            .run("UPDATE t SET id = id RETURNING id", limits(10))
            .await
            .unwrap()
            .unwrap();

        assert_eq!(
            (report.results[0].rows.len(), report.results[0].total),
            (10, Some(500)),
            "{label}"
        );

        // A value too long to show is cut and said so.
        let report = succeed(&session, "SELECT 'a', repeat('é', 20000)").await;

        assert_eq!(report.results[0].truncated, [[0, 1]], "{label}");
        assert_eq!(
            report.results[0].rows[0][1].as_ref().unwrap().chars().count(),
            10_000,
            "{label}"
        );

        drop(session);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_statement_can_be_cancelled_and_has_a_time_limit() {
    for server in servers() {
        let scratch = Scratch::new(&server, "sql_cancel").await;
        let session = Arc::new(EditorSession::open(&scratch.params).await.unwrap());
        let label = &server.label;
        let running = Arc::clone(&session);
        let slow = tokio::spawn(async move { running.run("SELECT pg_sleep(30)", limits(10)).await });

        // Until the server has it, there is nothing to cancel.
        sleeping(&scratch).await;

        // The tab is busy: a second run is turned away instead of queued behind.
        assert!(session.run("SELECT 1", limits(10)).await.unwrap().is_none(), "{label}");

        session.cancel().await.unwrap();

        let report = tokio::time::timeout(Duration::from_secs(10), slow)
            .await
            .expect("cancelled well before the sleep ends")
            .unwrap()
            .unwrap()
            .unwrap();

        assert_eq!(code(&report), "57014", "{label}");

        // The session goes on working, and each statement has the time it was given.
        let report = session
            .run(
                "SELECT pg_sleep(30)",
                Limits {
                    rows: 10,
                    timeout: Some(Duration::from_millis(200)),
                },
            )
            .await
            .unwrap()
            .unwrap();

        assert_eq!(code(&report), "57014", "{label}");
        assert_eq!(value(&session, "SELECT 1").await, "1", "{label}");

        // Asking for no limit takes back the one asked for before, and leaves alone one the script set.
        let unlimited = Limits {
            rows: 10,
            timeout: None,
        };
        let shown = async |script: &str| {
            let report = session.run(script, unlimited).await.unwrap().unwrap();

            report.results.last().unwrap().rows[0][0].clone().unwrap()
        };

        assert_eq!(shown("SHOW statement_timeout").await, "0", "{label}");
        assert_eq!(
            shown("SET statement_timeout = '7s'; SHOW statement_timeout").await,
            "7s",
            "{label}"
        );
        assert_eq!(shown("SHOW statement_timeout").await, "7s", "{label}");

        drop(session);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_tab_has_its_own_connection_and_a_limit_of_them() {
    for server in servers() {
        let scratch = Scratch::new(&server, "sql_tabs").await;
        let active = ActiveConnection::open(scratch.params.clone()).await.unwrap();
        let database = scratch.name.as_str();
        let label = &server.label;
        let first = active.editor("tab-1", database).await.unwrap().session;

        assert!(
            Arc::ptr_eq(&first, &active.editor("tab-1", database).await.unwrap().session),
            "{label}"
        );
        assert!(
            !Arc::ptr_eq(&first, &active.editor("tab-2", database).await.unwrap().session),
            "{label}"
        );

        // Eight tabs, all of them with a transaction open: a ninth would have to throw one away.
        for tab in 1..=8 {
            let session = active.editor(&format!("tab-{tab}"), database).await.unwrap().session;

            succeed(&session, "BEGIN").await;
        }

        let refused = active.editor("tab-9", database).await.map(|_| ());

        assert!(matches!(refused, Err(Error::Invalid(_))), "{label}: {refused:?}");

        // Once one is idle, it makes room.
        succeed(&first, "ROLLBACK").await;
        active.editor("tab-9", database).await.unwrap();
        assert!(active.open_editor("tab-1", database).is_none(), "{label}");
        assert!(active.open_editor("tab-2", database).is_some(), "{label}");

        active.release_database(database);
        assert!(active.open_editor("tab-2", database).is_none(), "{label}");

        drop(first);
        drop(active);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transaction_lost_with_its_connection_is_reported() {
    for server in servers() {
        let scratch = Scratch::new(&server, "sql_lost").await;
        let active = ActiveConnection::open(scratch.params.clone()).await.unwrap();
        let database = scratch.name.as_str();
        let label = &server.label;
        let session = active.editor("tab", database).await.unwrap().session;

        succeed(&session, "BEGIN").await;

        let pid: i32 = value(&session, "SELECT pg_backend_pid()").await.parse().unwrap();

        scratch
            .admin
            .execute("SELECT pg_terminate_backend($1)", &[&pid])
            .await
            .unwrap();

        // The closing of the connection takes a moment to be noticed.
        for _ in 0..100 {
            if session.is_closed() {
                break;
            }

            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let replaced = active.editor("tab", database).await.unwrap();

        assert!(replaced.lost_transaction, "{label}");
        assert_eq!(replaced.session.state(), TransactionState::Idle, "{label}");
        assert_eq!(value(&replaced.session, "SELECT 1").await, "1", "{label}");

        drop(session);
        drop(active);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn completion_names_the_relations_and_columns_of_a_database() {
    for server in servers() {
        let scratch = Scratch::new(&server, "sql_names").await;
        let label = &server.label;

        scratch
            .run(
                "CREATE SCHEMA apart;
                 CREATE TABLE apart.z (a int);
                 CREATE TABLE t (id int, gone int, name text);
                 ALTER TABLE t DROP COLUMN gone;
                 CREATE TABLE empty ();
                 CREATE TABLE parts (at date) PARTITION BY RANGE (at);
                 CREATE TABLE parts_2026 PARTITION OF parts FOR VALUES FROM ('2026-01-01') TO ('2027-01-01');
                 CREATE VIEW v AS SELECT id FROM t;",
            )
            .await;

        let names = completion(&scratch.client).await.unwrap();
        let tables: Vec<String> = names
            .tables
            .iter()
            .map(|table| format!("{}.{}({})", table.schema, table.name, table.columns.join(",")))
            .collect();

        assert_eq!(names.default_schema.as_deref(), Some("public"), "{label}");
        assert_eq!(
            tables,
            [
                "public.empty()",
                "public.parts(at)",
                "public.t(id,name)",
                "public.v(id)",
                "apart.z(a)"
            ],
            "{label}"
        );
        assert!(!names.truncated, "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn explaining_measures_a_statement_without_keeping_what_it_does() {
    for server in servers() {
        let scratch = Scratch::new(&server, "sql_explain").await;
        let session = EditorSession::open(&scratch.params).await.unwrap();
        let label = &server.label;
        let explain = async |script: &str, analyze: bool| {
            session
                .explain(script, analyze, None)
                .await
                .unwrap_or_else(|error| panic!("{script}\n{error:?}"))
                .expect("the tab was free")
        };

        scratch
            .run("CREATE TABLE t (id int); INSERT INTO t SELECT generate_series(1, 10)")
            .await;

        let planned = explain("DELETE FROM t;", false).await;

        assert!(
            planned.plan.as_deref().is_some_and(|plan| plan.contains("\"Plan\"")),
            "{label}"
        );
        assert!(!planned.plan.unwrap().contains("Actual"), "{label}");

        let measured = explain("DELETE FROM t", true).await;

        assert!(
            measured
                .plan
                .as_deref()
                .is_some_and(|plan| plan.contains("Actual Total Time")),
            "{label}"
        );
        assert_eq!(value(&session, "SELECT count(*) FROM t").await, "10", "{label}");

        // Inside a transaction, what was done before stays, and so does the transaction.
        succeed(&session, "BEGIN; INSERT INTO t VALUES (11)").await;
        explain("UPDATE t SET id = 0", true).await;

        let refused = explain("SELECT nope FROM t", true).await;
        let error = refused.error.expect("an error");

        assert_eq!(error.code, "42703", "{label}");
        assert_eq!(error.position, Some(8), "{label}");
        assert_eq!(refused.transaction, TransactionState::Active, "{label}");
        assert_eq!(
            value(&session, "SELECT count(*) FILTER (WHERE id > 0) FROM t").await,
            "11",
            "{label}"
        );
        succeed(&session, "ROLLBACK").await;

        for script in ["SELECT 1; SELECT 2", "EXPLAIN SELECT 1", "", "\\dt"] {
            let refused = session.explain(script, true, None).await;

            assert!(matches!(refused, Err(Error::Invalid(_))), "{label}: {script}");
        }

        drop(session);
        scratch.finish().await;
    }
}

fn cell(key: &[&str], column: &str, value: Option<&str>, returning: &[&str]) -> CellChange {
    CellChange {
        schema: "public".to_owned(),
        table: "t".to_owned(),
        key: key.iter().map(ToString::to_string).collect(),
        column: column.to_owned(),
        value: value.map(ToOwned::to_owned),
        returning: returning.iter().map(ToString::to_string).collect(),
    }
}

async fn change(session: &EditorSession, change: CellChange) -> Result<Changed, Error> {
    session
        .change(change)
        .await
        .map(|changed| changed.expect("the tab was free"))
}

fn texts(values: &[Option<String>]) -> Vec<Option<&str>> {
    values.iter().map(Option::as_deref).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_rows_of_one_table_with_its_key_can_be_edited() {
    for server in servers() {
        let scratch = Scratch::new(&server, "sql_editable").await;
        let session = EditorSession::open(&scratch.params).await.unwrap();
        let label = &server.label;

        scratch
            .run(
                "CREATE TABLE u (id int PRIMARY KEY);
                 INSERT INTO u VALUES (1);
                 CREATE TABLE t (
                     gone int,
                     id int PRIMARY KEY,
                     name text,
                     made int GENERATED ALWAYS AS (id * 2) STORED,
                     u int REFERENCES u
                 );
                 ALTER TABLE t DROP COLUMN gone;
                 CREATE VIEW v AS SELECT * FROM t;
                 CREATE TABLE keyless (name text);",
            )
            .await;

        let report = succeed(
            &session,
            "SELECT name AS n, upper(name), id, made, u FROM t ORDER BY id",
        )
        .await;
        let editable = report.results[0].editable.as_ref().expect("editable");
        let columns: Vec<Option<&str>> = editable
            .columns
            .iter()
            .map(|column| column.as_ref().map(|column| column.name.as_str()))
            .collect();

        assert_eq!(
            (editable.schema.as_str(), editable.table.as_str()),
            ("public", "t"),
            "{label}"
        );
        assert_eq!(
            columns,
            [Some("name"), None, Some("id"), Some("made"), Some("u")],
            "{label}"
        );
        assert_eq!(editable.key, [2], "{label}");
        assert_eq!(editable.foreign_keys[0].table, "u", "{label}");

        for script in [
            "SELECT name FROM t",
            "SELECT id, name FROM v",
            "SELECT * FROM keyless",
            "SELECT a.id, b.name FROM t a, t b",
            "SELECT t.* FROM t JOIN u ON u.id = t.u",
            "SELECT id::text, name FROM t",
            "SELECT 1",
            "SELECT * FROM pg_catalog.pg_class LIMIT 1",
            "SHOW search_path",
        ] {
            let report = succeed(&session, script).await;

            assert!(report.results[0].editable.is_none(), "{label}: {script}");
        }

        // Inside a transaction too, which looking into the catalog leaves as it was.
        let report = succeed(&session, "BEGIN; SELECT * FROM t").await;

        assert!(report.results[1].editable.is_some(), "{label}");
        assert_eq!(report.transaction, TransactionState::Active, "{label}");

        drop(session);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cell_is_changed_in_one_row_on_the_tabs_own_connection() {
    for server in servers() {
        let scratch = Scratch::new(&server, "sql_change").await;
        let session = EditorSession::open(&scratch.params).await.unwrap();
        let label = &server.label;

        scratch
            .run(
                "CREATE TABLE t (
                     day date PRIMARY KEY,
                     note text,
                     flag bool,
                     len int GENERATED ALWAYS AS (length(note)) STORED
                 );
                 INSERT INTO t VALUES ('2026-02-01', 'febrero', true), ('2026-01-02', 'enero', false);",
            )
            .await;

        // A date is written and read as this session says, which is why the change goes through it.
        let report = succeed(
            &session,
            "SET DateStyle = 'SQL, DMY'; SELECT * FROM t ORDER BY day DESC",
        )
        .await;
        let day = report.results[1].rows[0][0].clone().unwrap();

        assert_eq!(day, "01/02/2026", "{label}");

        let returning = ["day", "note", "flag", "len"];
        let changed = change(&session, cell(&[&day], "note", Some("otro"), &returning))
            .await
            .unwrap();

        // Written as a query would show them, the generated column with the rest.
        assert_eq!(
            texts(&changed.values),
            [Some("01/02/2026"), Some("otro"), Some("t"), Some("4")],
            "{label}"
        );
        assert_eq!(changed.transaction, TransactionState::Idle, "{label}");
        assert_eq!(
            value(&session, "SELECT string_agg(note, ',' ORDER BY day) FROM t").await,
            "enero,otro",
            "{label}"
        );

        let cleared = change(&session, cell(&[&day], "note", None, &["note", "len"]))
            .await
            .unwrap();

        assert_eq!(texts(&cleared.values), [None, None], "{label}");

        // A change of the key returns the new one.
        let moved = change(&session, cell(&[&day], "day", Some("03/02/2026"), &["day"]))
            .await
            .unwrap();

        assert_eq!(texts(&moved.values), [Some("03/02/2026")], "{label}");

        let gone = change(&session, cell(&[&day], "note", Some("x"), &["note"])).await;

        assert!(matches!(gone, Err(Error::Invalid(_))), "{label}: {gone:?}");

        // In the person's transaction a change can be rolled back, and a refused one leaves it usable.
        succeed(&session, "BEGIN").await;

        let day = "03/02/2026";
        let changed = change(&session, cell(&[day], "note", Some("dentro"), &["note"]))
            .await
            .unwrap();

        assert_eq!(changed.transaction, TransactionState::Active, "{label}");

        let refused = change(&session, cell(&[day], "flag", Some("quizá"), &["flag"])).await;

        assert_eq!(common::code(refused), "22P02", "{label}");
        assert_eq!(
            value(&session, "SELECT note FROM t WHERE day = '03/02/2026'").await,
            "dentro",
            "{label}"
        );
        assert_eq!(value(&session, "SHOW lock_timeout").await, "0", "{label}");
        succeed(&session, "ROLLBACK").await;
        assert_eq!(
            value(&session, "SELECT count(*) FROM t WHERE note = 'dentro'").await,
            "0",
            "{label}"
        );

        // A row another transaction holds is given up on, not waited for.
        scratch
            .run("BEGIN; UPDATE t SET note = 'ajeno' WHERE day = '2026-02-03'")
            .await;

        let locked = change(&session, cell(&[day], "note", Some("x"), &["note"])).await;

        assert_eq!(common::code(locked), "55P03", "{label}");
        scratch.run("ROLLBACK").await;

        // A failed transaction takes nothing.
        run(&session, "BEGIN; SELECT 1 / 0").await;

        let failed = change(&session, cell(&[day], "note", Some("x"), &["note"])).await;

        assert!(matches!(failed, Err(Error::Invalid(_))), "{label}: {failed:?}");
        succeed(&session, "ROLLBACK").await;

        drop(session);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_that_names_several_rows_changes_none() {
    for server in servers() {
        let scratch = Scratch::new(&server, "sql_inherited").await;
        let session = EditorSession::open(&scratch.params).await.unwrap();
        let label = &server.label;

        // The primary key of a parent says nothing about the rows of its children.
        scratch
            .run(
                "CREATE TABLE t (id int PRIMARY KEY, note text);
                 CREATE TABLE child () INHERITS (t);
                 INSERT INTO t VALUES (1, 'a');
                 INSERT INTO child VALUES (1, 'b');",
            )
            .await;

        let refused = change(&session, cell(&["1"], "note", Some("z"), &["note"])).await;

        assert!(matches!(refused, Err(Error::Invalid(_))), "{label}: {refused:?}");
        assert_eq!(
            value(&session, "SELECT string_agg(note, ',' ORDER BY note) FROM t").await,
            "a,b",
            "{label}"
        );

        drop(session);
        scratch.finish().await;
    }
}
