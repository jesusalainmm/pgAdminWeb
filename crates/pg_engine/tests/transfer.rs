mod common;

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{StreamExt, TryStreamExt};
use pg_engine::dump::{self, Contents, Dump, Tool};
use pg_engine::export::{self, Chunks, Context, Csv, Format, Source};
use pg_engine::import::{self, CsvImport, Encoding, Progress};
use pg_engine::{Client, ConnectionParams, Error};

use common::{Scratch, TestServer, open, servers};

const STRUCTURE: &str = r#"
    CREATE SCHEMA "Ventas";
    CREATE TABLE "Ventas"."Clientes" (
        id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
        nombre text NOT NULL,
        nota text,
        "Saldo" numeric(12,2),
        doble numeric GENERATED ALWAYS AS ("Saldo" * 2) STORED,
        datos jsonb,
        etiquetas text[],
        binario bytea,
        creado timestamptz
    );
    CREATE TABLE "Ventas".serie (id serial PRIMARY KEY, n int);
"#;

const ROWS: &str = r#"
    INSERT INTO "Ventas"."Clientes" (nombre, nota, "Saldo", datos, etiquetas, binario, creado) VALUES
        ('Ana, la "grande"', NULL, 10.5, '{"a":1}', '{"x,y",z}', '\x00ff', '2026-01-02 03:04:05.6+00'),
        (E'Línea\nsegunda\r\ntercera\t\\', '', -3, '[]', '{}', '', NULL),
        ('O''Brien; $$', '\.', NULL, NULL, NULL, NULL, 'infinity');
    INSERT INTO "Ventas".serie (n) VALUES (10), (20), (30);
"#;

const CLIENTES: &str = r#"SELECT c::text FROM "Ventas"."Clientes" c ORDER BY id"#;
const SERIE: &str = r#"SELECT s::text FROM "Ventas".serie s ORDER BY id"#;

async fn scratch(server: &TestServer, test: &str, rows: bool) -> Scratch {
    let scratch = Scratch::new(server, test).await;

    // The same instant is written the same whoever reads it.
    scratch.run("SET TimeZone = 'UTC'").await;
    scratch.run(STRUCTURE).await;

    if rows {
        scratch.run(ROWS).await;
    }

    scratch
}

async fn column(client: &Client, sql: &str) -> Vec<String> {
    client
        .query(sql, &[])
        .await
        .unwrap_or_else(|error| panic!("{sql}\n{error:?}"))
        .iter()
        .map(|row| row.get(0))
        .collect()
}

/// The identifier the next row gets, which tells whether the sequence moved past the imported ones.
async fn next_id(client: &Client, insert: &str) -> i32 {
    client.query_one(insert, &[]).await.unwrap().get(0)
}

const NEXT_CLIENTE: &str = r#"INSERT INTO "Ventas"."Clientes" (nombre) VALUES ('Nuevo') RETURNING id"#;
const NEXT_SERIE: &str = r#"INSERT INTO "Ventas".serie (n) VALUES (0) RETURNING id"#;

async fn collect(chunks: Chunks) -> Vec<u8> {
    chunks
        .try_fold(Vec::new(), |mut all, chunk| async move {
            all.extend_from_slice(&chunk);

            Ok(all)
        })
        .await
        .unwrap()
}

fn relation(name: &str) -> Source {
    Source::Relation {
        schema: "Ventas".to_owned(),
        name: name.to_owned(),
    }
}

async fn exported(params: &ConnectionParams, source: &Source, format: &Format) -> Vec<u8> {
    collect(export::export(params, source, format).await.unwrap()).await
}

fn refused(result: Result<Chunks, Error>) -> Error {
    match result {
        Ok(_) => panic!("the export should have been refused"),
        Err(error) => error,
    }
}

fn csv(delimiter: char, header: bool, null: &str) -> Format {
    Format::Csv(Csv {
        delimiter,
        header,
        null: null.to_owned(),
        bom: true,
    })
}

fn into(table: &str, columns: &[Option<&str>]) -> CsvImport {
    CsvImport {
        schema: "Ventas".to_owned(),
        table: table.to_owned(),
        columns: columns.iter().map(|column| column.map(str::to_owned)).collect(),
        header: true,
        delimiter: ',',
        null: String::new(),
        encoding: Encoding::Utf8,
        truncate: false,
    }
}

async fn load(params: &ConnectionParams, import: &CsvImport, data: &[u8]) -> Result<u64, import::Failure> {
    let client = open(params).await;

    import::csv(&client, import, data, &Progress::new(data.len())).await
}

async fn run(
    params: &ConnectionParams,
    script: &str,
    single_transaction: bool,
) -> Result<import::Snapshot, import::Failure> {
    let client = open(params).await;

    import::script(&client, script, single_transaction, &Progress::new(script.len())).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_csv_export_reads_back_the_same() {
    for server in servers() {
        let source = scratch(&server, "csv_from", true).await;
        let target = scratch(&server, "csv_to", false).await;
        let label = &server.label;

        let data = exported(&source.params, &relation("Clientes"), &csv(';', true, "\\N")).await;

        assert!(data.starts_with(b"\xEF\xBB\xBFid;nombre;"), "{label}");

        // The computed column is in the file and left out; the identity one is written as the file says.
        let mut import = into(
            "Clientes",
            &[
                Some("id"),
                Some("nombre"),
                Some("nota"),
                Some("Saldo"),
                None,
                Some("datos"),
                Some("etiquetas"),
                Some("binario"),
                Some("creado"),
            ],
        );
        import.delimiter = ';';
        import.null = "\\N".to_owned();

        assert_eq!(load(&target.params, &import, &data).await.unwrap(), 3, "{label}");
        assert_eq!(
            column(&target.client, CLIENTES).await,
            column(&source.client, CLIENTES).await,
            "{label}"
        );
        assert_eq!(next_id(&target.client, NEXT_CLIENTE).await, 4, "{label}");

        // Every field mapped, so `COPY` writes straight into the table.
        let data = exported(&source.params, &relation("serie"), &csv(',', false, "")).await;
        let mut import = into("serie", &[Some("id"), Some("n")]);
        import.header = false;

        assert_eq!(load(&target.params, &import, &data).await.unwrap(), 3, "{label}");
        assert_eq!(column(&target.client, SERIE).await, column(&source.client, SERIE).await);
        assert_eq!(next_id(&target.client, NEXT_SERIE).await, 4, "{label}");

        // Emptied first, in the same transaction.
        import.truncate = true;

        assert_eq!(load(&target.params, &import, &data).await.unwrap(), 3, "{label}");
        assert_eq!(column(&target.client, SERIE).await.len(), 3, "{label}");

        source.finish().await;
        target.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_csv_that_cannot_go_in_leaves_the_table_as_it_was() {
    for server in servers() {
        let scratch = scratch(&server, "csv_errors", true).await;
        let label = &server.label;
        let before = column(&scratch.client, SERIE).await;
        let mut import = into("serie", &[Some("n")]);
        import.truncate = true;

        let failure = load(&scratch.params, &import, b"n\n1\nuno\n3\n").await.unwrap_err();

        assert_eq!(failure.line, Some(3), "{label}: {}", failure.message);
        assert!(failure.message.contains("22P02"), "{label}: {}", failure.message);
        assert_eq!(column(&scratch.client, SERIE).await, before, "{label}");

        for (table, columns, message) in [
            ("serie", vec![Some("nada")], "no tiene la columna"),
            ("serie", vec![Some("n"), Some("n")], "dos veces"),
            ("serie", vec![None, None], "al menos una columna"),
            ("Clientes", vec![Some("doble")], "la calcula PostgreSQL"),
            ("ninguna", vec![Some("n")], "en una tabla"),
        ] {
            let failure = load(&scratch.params, &into(table, &columns), b"a\n1\n")
                .await
                .unwrap_err();

            assert!(failure.message.contains(message), "{label}: {}", failure.message);
        }

        let mut import = into("Clientes", &[Some("nombre")]);
        import.encoding = Encoding::Latin1;

        assert_eq!(load(&scratch.params, &import, b"nombre\nJos\xe9\n").await.unwrap(), 1);

        // A byte order mark isn't part of the first value.
        import.encoding = Encoding::Utf8;
        import.header = false;

        assert_eq!(load(&scratch.params, &import, b"\xEF\xBB\xBFEva\n").await.unwrap(), 1);

        let names = column(
            &scratch.client,
            r#"SELECT nombre FROM "Ventas"."Clientes" WHERE id > 3 ORDER BY id"#,
        )
        .await;

        assert_eq!(names, ["José", "Eva"], "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn json_is_an_array_or_a_line_for_each_row() {
    for server in servers() {
        let scratch = scratch(&server, "json", true).await;
        let label = &server.label;
        let data = exported(&scratch.params, &relation("Clientes"), &Format::Json { lines: false }).await;
        let rows: Vec<serde_json::Value> = serde_json::from_slice(&data).unwrap();

        assert_eq!(rows.len(), 3, "{label}");
        assert_eq!(rows[0]["nombre"], "Ana, la \"grande\"");
        assert_eq!(rows[0]["datos"]["a"], 1);
        assert_eq!(rows[0]["nota"], serde_json::Value::Null);
        assert_eq!(rows[1]["nota"], "");

        let data = exported(&scratch.params, &relation("serie"), &Format::Json { lines: true }).await;
        let lines: Vec<serde_json::Value> = String::from_utf8(data)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();

        assert_eq!(lines.len(), 3, "{label}");
        assert_eq!(lines[2]["n"], 30);

        scratch.run(r#"DELETE FROM "Ventas".serie"#).await;

        let data = exported(&scratch.params, &relation("serie"), &Format::Json { lines: false }).await;

        assert_eq!(data, b"[]\n", "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn insert_statements_rebuild_the_rows_and_move_the_sequences() {
    for server in servers() {
        let source = scratch(&server, "inserts_from", true).await;
        let target = scratch(&server, "inserts_to", false).await;
        let label = &server.label;

        for (table, rows) in [("Clientes", CLIENTES), ("serie", SERIE)] {
            let format = Format::Sql { skip_conflicts: true };
            let script = String::from_utf8(exported(&source.params, &relation(table), &format).await).unwrap();

            run(&target.params, &script, true)
                .await
                .unwrap_or_else(|failure| panic!("{label}: {}\n{script}", failure.message));
            // Rows that are already there are skipped.
            run(&target.params, &script, true).await.unwrap();

            assert_eq!(
                column(&target.client, rows).await,
                column(&source.client, rows).await,
                "{label} {table}"
            );
        }

        assert_eq!(next_id(&target.client, NEXT_CLIENTE).await, 4, "{label}");
        assert_eq!(next_id(&target.client, NEXT_SERIE).await, 4, "{label}");

        source.finish().await;
        target.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_query_is_exported_as_it_was_read_and_cannot_write() {
    for server in servers() {
        let scratch = scratch(&server, "query", true).await;
        let label = &server.label;

        scratch
            .run(
                r#"CREATE FUNCTION "Ventas".borra() RETURNS int LANGUAGE sql
                   AS 'DELETE FROM "Ventas".serie RETURNING 1'"#,
            )
            .await;

        let query = |sql: &str, role: Option<&str>| Source::Query {
            sql: sql.to_owned(),
            context: Context {
                search_path: Some("\"Ventas\"".to_owned()),
                role: role.map(str::to_owned),
                time_zone: None,
            },
        };
        let format = csv(',', true, "");
        let data = exported(
            &scratch.params,
            &query("SELECT id, n FROM serie ORDER BY id LIMIT 2;", None),
            &format,
        )
        .await;

        assert_eq!(data, b"\xEF\xBB\xBFid,n\n1,10\n2,20\n", "{label}");

        for sql in [
            "DELETE FROM serie",
            "SELECT 1; SELECT 2",
            "SELECT 1) TO PROGRAM 'x' WITH (FORMAT csv",
        ] {
            let error = refused(export::export(&scratch.params, &query(sql, None), &format).await);

            assert!(matches!(error, Error::Invalid(_)), "{label} {sql}: {error:?}");
        }

        let error = refused(export::export(&scratch.params, &query("SELECT borra()", None), &format).await);

        assert!(
            matches!(&error, Error::Db(db) if db.code == "25006"),
            "{label}: {error:?}"
        );

        let error = refused(
            export::export(
                &scratch.params,
                &query(r#"SELECT * FROM "Ventas".serie"#, Some("app_user")),
                &format,
            )
            .await,
        );

        assert!(
            matches!(&error, Error::Db(db) if db.code == "42501"),
            "{label}: {error:?}"
        );

        let error = refused(export::export(&scratch.params, &relation("nada"), &format).await);

        assert!(
            matches!(&error, Error::Db(db) if db.code == "42P01"),
            "{label}: {error:?}"
        );

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_abandoned_export_stops_its_query() {
    for server in servers() {
        let scratch = scratch(&server, "abandoned", false).await;
        let source = Source::Query {
            sql: "SELECT repeat('x', 100000), pg_sleep(CASE WHEN g > 2 THEN 60 ELSE 0 END) \
                  FROM generate_series(1, 4) AS g"
                .to_owned(),
            context: Context::default(),
        };
        let mut chunks = export::export(&scratch.params, &source, &csv(',', false, ""))
            .await
            .unwrap();

        assert!(chunks.next().await.unwrap().is_ok());
        drop(chunks);

        let mut running = i64::MAX;

        for _ in 0..100 {
            running = scratch
                .admin
                .query_one(
                    "SELECT count(*) FROM pg_stat_activity WHERE datname = $1 AND wait_event = 'PgSleep'",
                    &[&scratch.name],
                )
                .await
                .unwrap()
                .get(0);

            if running == 0 {
                break;
            }

            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        assert_eq!(running, 0, "{}", server.label);

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_script_stops_at_its_first_error() {
    for server in servers() {
        let scratch = scratch(&server, "script", false).await;
        let label = &server.label;
        let count = r#"SELECT count(*)::text FROM "Ventas".serie"#;
        let script = "INSERT INTO \"Ventas\".serie (n) VALUES (1);\n\nINSERT INTO \"Ventas\".serie (n) VALUES ('x');\n\
                      INSERT INTO \"Ventas\".serie (n) VALUES (2);\n";

        let failure = run(&scratch.params, script, true).await.unwrap_err();

        assert_eq!(
            (failure.statement, failure.line, failure.kept),
            (Some(2), Some(3), 0),
            "{label}: {}",
            failure.message
        );
        assert_eq!(column(&scratch.client, count).await, ["0"], "{label}");

        let failure = run(&scratch.params, script, false).await.unwrap_err();

        assert_eq!(failure.kept, 1, "{label}");
        assert_eq!(column(&scratch.client, count).await, ["1"], "{label}");

        // A block of rows, whose errors are counted from where it starts.
        let script = "-- filas\nCOPY \"Ventas\".serie (id, n) FROM stdin;\n10\t1\n11\tx\n\\.\n";
        let failure = run(&scratch.params, script, true).await.unwrap_err();

        assert_eq!(failure.line, Some(4), "{label}: {}", failure.message);

        let script = "COPY \"Ventas\".serie (id, n) FROM stdin;\n10\t1\n11\t\\N\n\\.\nSELECT 1;\n";
        let done = run(&scratch.params, script, true).await.unwrap();

        assert_eq!((done.statements, done.rows), (2, 2), "{label}");
        assert_eq!(done.done, done.total, "{label}");

        let script = "BEGIN;\nINSERT INTO \"Ventas\".serie (n) VALUES (7);\nCOMMIT;";
        let failure = run(&scratch.params, script, true).await.unwrap_err();

        assert!(
            failure.message.contains("transacciones"),
            "{label}: {}",
            failure.message
        );

        run(&scratch.params, script, false).await.unwrap();

        assert_eq!(column(&scratch.client, count).await, ["4"], "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_statement_cannot_hide_another() {
    for server in servers() {
        let scratch = scratch(&server, "hidden", true).await;
        // With backslashes read as escapes, the string ends early and a `DELETE` follows it. Split as the file was
        // read, that is all one string. PostgreSQL 19 no longer lets the setting be turned off at all.
        let script = "SET standard_conforming_strings = off;\nSELECT 'a\\''; DELETE FROM \"Ventas\".serie; SELECT '';";
        let analysis = import::analyze(script, false).unwrap();

        assert_eq!(analysis.risky, 0, "the file does not show it");

        for single_transaction in [true, false] {
            run(&scratch.params, script, single_transaction).await.unwrap_err();
        }

        assert_eq!(
            column(&scratch.client, r#"SELECT count(*)::text FROM "Ventas".serie"#).await,
            ["3"],
            "{}",
            server.label
        );

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_script_undoes_its_transaction() {
    for server in servers() {
        let scratch = scratch(&server, "cancel", false).await;
        let client = open(&scratch.params).await;
        let canceller = client.canceller();
        let script = "INSERT INTO \"Ventas\".serie (n) VALUES (1);\nSELECT pg_sleep(60);";
        let progress = Arc::new(Progress::new(script.len()));
        let running = tokio::spawn({
            let progress = Arc::clone(&progress);

            async move { import::script(&client, script, true, &progress).await }
        });

        while progress.snapshot().statements < 1 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        tokio::time::sleep(Duration::from_millis(200)).await;
        progress.cancel();
        canceller.cancel().await.unwrap();

        let failure = running.await.unwrap().unwrap_err();

        assert!(failure.cancelled, "{}: {}", server.label, failure.message);
        assert_eq!(
            column(&scratch.client, r#"SELECT count(*)::text FROM "Ventas".serie"#).await,
            ["0"]
        );

        scratch.finish().await;
    }
}

/// `pg_dump` from `PGWEB_PG_DUMP`, or the newest one installed.
async fn tool() -> Tool {
    dump::locate(std::env::var("PGWEB_PG_DUMP").ok().as_deref())
        .await
        .expect("a pg_dump that can dump the newest server tested; set PGWEB_PG_DUMP")
}

fn restore(tool: &Tool, params: &ConnectionParams, archive: &[u8]) {
    let program = tool
        .pg_dump
        .with_file_name(format!("pg_restore{}", std::env::consts::EXE_SUFFIX));
    let mut child = Command::new(program)
        .args(["--exit-on-error", "--no-password", "--host", &params.host])
        .args(["--port", &params.port.to_string()])
        .args(["--username", &params.user, "--dbname", &params.dbname])
        .env("PGPASSWORD", params.password.expose())
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();

    child.stdin.take().unwrap().write_all(archive).unwrap();

    assert!(child.wait().unwrap().success());
}

async fn major(client: &Client) -> u32 {
    let version: String = client
        .query_one("SELECT current_setting('server_version_num')", &[])
        .await
        .unwrap()
        .get(0);

    version.parse::<u32>().unwrap() / 10_000
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dump_restores_into_an_empty_database() {
    let tool = tool().await;

    for server in servers() {
        let source = scratch(&server, "dump_from", true).await;
        let label = &server.label;
        let server_major = major(&source.client).await;

        for inserts in [false, true] {
            let target = Scratch::new(&server, if inserts { "dump_inserts" } else { "dump_copy" }).await;
            let options = Dump {
                inserts,
                ..Dump::default()
            };
            let script = collect(dump::dump(&tool, &source.params, server_major, &options).await.unwrap()).await;
            let script = String::from_utf8(script).unwrap();

            run(&target.params, &script, false)
                .await
                .unwrap_or_else(|failure| panic!("{label}: {} (línea {:?})", failure.message, failure.line));

            target.run("SET TimeZone = 'UTC'").await;

            assert_eq!(
                column(&target.client, CLIENTES).await,
                column(&source.client, CLIENTES).await,
                "{label}"
            );
            assert_eq!(column(&target.client, SERIE).await, column(&source.client, SERIE).await);

            target.finish().await;
        }

        let options = Dump {
            custom: true,
            ..Dump::default()
        };
        let archive = collect(dump::dump(&tool, &source.params, server_major, &options).await.unwrap()).await;

        assert!(archive.starts_with(b"PGDMP"), "{label}");

        // The binary format arrives byte for byte: `pg_restore` reads all of it.
        let target = Scratch::new(&server, "dump_custom").await;

        restore(&tool, &target.params, &archive);
        target.run("SET TimeZone = 'UTC'").await;

        assert_eq!(
            column(&target.client, CLIENTES).await,
            column(&source.client, CLIENTES).await,
            "{label}"
        );

        target.finish().await;

        let options = Dump {
            contents: Contents::Schema,
            table: Some(("Ventas".to_owned(), "serie".to_owned())),
            ..Dump::default()
        };
        let script = collect(dump::dump(&tool, &source.params, server_major, &options).await.unwrap()).await;
        let script = String::from_utf8(script).unwrap();

        assert!(script.contains("CREATE TABLE \"Ventas\".serie"), "{label}");
        assert!(!script.contains("Clientes"), "{label}");
        assert!(!script.contains("COPY "), "{label}");

        let globals = collect(dump::globals(&tool, &source.params, server_major).await.unwrap()).await;
        let globals = String::from_utf8(globals).unwrap();

        assert!(globals.contains("CREATE ROLE app_user"), "{label}: {globals}");
        assert!(!globals.contains("PASSWORD"), "{label}");

        let mut wrong = source.params.clone();
        wrong.password = pg_engine::Secret::new("incorrecta-9f3a");

        let error = refused(dump::dump(&tool, &wrong, server_major, &Dump::default()).await);

        assert!(error.to_string().contains("pg_dump falló"), "{label}: {error}");
        assert!(!error.to_string().contains("incorrecta-9f3a"), "{label}: {error}");

        source.finish().await;
    }
}
