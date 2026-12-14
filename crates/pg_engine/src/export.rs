//! Data out of a table or a query as it is read: CSV, JSON or `INSERT` statements.
//!
//! Each export has a connection of its own, in a read-only transaction, and hands over chunks as the server gives the
//! rows, waiting when whoever takes them is slow. Dropping the stream cancels the query.

use std::pin::{Pin, pin};

use bytes::{Bytes, BytesMut};
use futures_util::{Stream, StreamExt, TryStreamExt, stream};
use tokio::sync::mpsc::{Receiver, Sender, channel};

use crate::browse;
use crate::connect::{Client, connect};
use crate::error::{Error, Result};
use crate::params::ConnectionParams;
use crate::quoting::{quote_ident, quote_literal, quote_qualified};
use crate::sql::split;

/// What a chunk gathers before it is handed over.
const CHUNK: usize = 64 * 1024;
const BOM: &[u8] = b"\xEF\xBB\xBF";

pub type Chunks = Pin<Box<dyn Stream<Item = Result<Bytes>> + Send>>;

#[derive(Debug, Clone)]
pub struct Csv {
    pub delimiter: char,
    pub header: bool,
    /// How `NULL` is written. An empty one is told from an empty text, which is written `""`.
    pub null: String,
    /// A byte order mark, which Excel needs to read UTF-8.
    pub bom: bool,
}

#[derive(Debug, Clone)]
pub enum Format {
    Csv(Csv),
    /// An array of objects, or one object per line.
    Json {
        lines: bool,
    },
    /// `INSERT` statements, only of a table.
    Sql {
        skip_conflicts: bool,
    },
}

/// What a query read in the editor was run with, so that it reads the same when exported.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub search_path: Option<String>,
    pub role: Option<String>,
    pub time_zone: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Source {
    Relation { schema: String, name: String },
    Query { sql: String, context: Context },
}

/// The rows of `source`, written as `format` says. An error before the first chunk is returned at once; one after it
/// comes through the stream, which ends there.
pub async fn export(params: &ConnectionParams, source: &Source, format: &Format) -> Result<Chunks> {
    let query = match source {
        Source::Relation { schema, name } => format!("SELECT * FROM {}", quote_qualified(schema, name)?),
        Source::Query { sql, .. } => exportable(sql)?.to_owned(),
    };

    if let Format::Csv(csv) = format {
        check(csv)?;
    }

    let client = connect(params).await?;

    // Values are written so that they read back the same anywhere.
    client
        .batch_execute(
            "SET statement_timeout = 0; SET DateStyle = 'ISO, MDY'; SET IntervalStyle = 'postgres';
             SET extra_float_digits = 1; SET bytea_output = 'hex'; SET standard_conforming_strings = on;
             SET client_encoding = 'UTF8'",
        )
        .await?;

    if let Source::Query { context, .. } = source {
        apply(&client, context).await?;
    }

    // One snapshot for all that is read. The first query fixes that the transaction can only read: nothing a query
    // calls can make it writable afterwards.
    client
        .batch_execute("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY; SELECT 1")
        .await?;

    let job = match format {
        Format::Csv(csv) => Job::Copy {
            sql: copy_statement(&query, csv)?,
            bom: csv.bom,
        },
        Format::Json { lines } => Job::Json {
            sql: format!("SELECT pg_catalog.row_to_json(pgweb_row)::text FROM (\n{query}\n) AS pgweb_row"),
            lines: *lines,
        },
        Format::Sql { skip_conflicts } => {
            let Source::Relation { schema, name } = source else {
                return Err(Error::Invalid(
                    "Las sentencias INSERT solo se pueden exportar de una tabla.".to_owned(),
                ));
            };

            inserts(&client, schema, name, *skip_conflicts).await?
        }
    };

    start(client, job).await
}

/// The query inside an export: one statement that only reads and can't end the parentheses put around it.
pub fn exportable(sql: &str) -> Result<&str> {
    let mut statements = split(sql, false).into_iter();

    match (statements.next(), statements.next()) {
        (Some(statement), None) if statement.is_exportable() => Ok(statement.text),
        _ => Err(Error::Invalid(
            "Solo se puede exportar el resultado de una sola consulta que lea datos.".to_owned(),
        )),
    }
}

fn check(csv: &Csv) -> Result<()> {
    if !csv.delimiter.is_ascii() || matches!(csv.delimiter, '\n' | '\r' | '"' | '\0' | '\\') {
        return Err(Error::Invalid("Ese separador no se admite.".to_owned()));
    }

    if csv.null.len() > 20 || csv.null.contains(['\n', '\r', '"', '\0']) || csv.null.contains(csv.delimiter) {
        return Err(Error::Invalid("Ese texto para NULL no se admite.".to_owned()));
    }

    Ok(())
}

fn copy_statement(query: &str, csv: &Csv) -> Result<String> {
    Ok(format!(
        "COPY (\n{query}\n) TO STDOUT WITH (FORMAT csv, HEADER {}, DELIMITER {}, NULL {}, ENCODING 'UTF8')",
        csv.header,
        quote_literal(&csv.delimiter.to_string())?,
        quote_literal(&csv.null)?
    ))
}

async fn apply(client: &Client, context: &Context) -> Result<()> {
    const SET: &str = "SELECT pg_catalog.set_config($1, $2, false)";

    if let Some(search_path) = &context.search_path {
        client.execute(SET, &[&"search_path", search_path]).await?;
    }

    if let Some(time_zone) = &context.time_zone {
        client.execute(SET, &[&"TimeZone", time_zone]).await?;
    }

    // Last: what follows is read with the privileges of that role.
    if let Some(role) = &context.role
        && *role != client.info().session_user
    {
        client
            .batch_execute(&format!("SET ROLE {}", quote_ident(role)?))
            .await?;
    }

    Ok(())
}

enum Job {
    Copy {
        sql: String,
        bom: bool,
    },
    Json {
        sql: String,
        lines: bool,
    },
    /// The query gives each statement whole.
    Inserts {
        sql: String,
        params: Vec<String>,
        header: String,
        footer: String,
    },
}

/// The columns that own a sequence, whose next value has to be moved past the rows that were inserted.
const SEQUENCES: &str = "
    SELECT a.attname::text
      FROM pg_catalog.pg_attribute a
     WHERE a.attrelid = $1::text::regclass AND a.attnum > 0 AND NOT a.attisdropped AND a.attgenerated = ''
       AND pg_catalog.pg_get_serial_sequence($1, a.attname) IS NOT NULL
     ORDER BY a.attnum";

async fn inserts(client: &Client, schema: &str, name: &str, skip_conflicts: bool) -> Result<Job> {
    let table = browse::describe(client, schema, name)
        .await?
        .filter(|table| table.writable)
        .ok_or_else(|| Error::Invalid("Las sentencias INSERT solo se pueden exportar de una tabla.".to_owned()))?;
    let relation = quote_qualified(schema, name)?;
    // PostgreSQL computes generated columns: a value for one is refused.
    let columns: Vec<_> = table.columns.iter().filter(|column| !column.generated).collect();
    let conflicts = if skip_conflicts { " ON CONFLICT DO NOTHING" } else { "" };
    let (expression, params) = if columns.is_empty() {
        (
            "$1::text".to_owned(),
            vec![format!("INSERT INTO {relation} DEFAULT VALUES{conflicts};\n")],
        )
    } else {
        let names = columns
            .iter()
            .map(|column| quote_ident(&column.name))
            .collect::<Result<Vec<_>>>()?;
        let overriding = if columns.iter().any(|column| column.identity == Some("always")) {
            " OVERRIDING SYSTEM VALUE"
        } else {
            ""
        };
        // Joined with `||`: a function takes no more than 100 arguments, and a table can have more columns.
        let values = names
            .iter()
            .map(|column| format!("pg_catalog.quote_nullable({column})"))
            .collect::<Vec<_>>()
            .join(" || ', ' || ");

        (
            format!("$1::text || {values} || $2::text"),
            vec![
                format!("INSERT INTO {relation} ({}){overriding} VALUES (", names.join(", ")),
                format!("){conflicts};\n"),
            ],
        )
    };
    let mut footer = String::new();

    for row in client.query(SEQUENCES, &[&relation]).await? {
        let column: String = row.get(0);
        let quoted = quote_ident(&column)?;

        footer.push_str(&format!(
            "SELECT pg_catalog.setval(pg_catalog.pg_get_serial_sequence({}, {}), COALESCE(max({quoted}), 1), \
             max({quoted}) IS NOT NULL) FROM {relation};\n",
            quote_literal(&relation)?,
            quote_literal(&column)?
        ));
    }

    Ok(Job::Inserts {
        sql: format!("SELECT {expression} FROM {relation}"),
        params,
        header: format!(
            "-- PostgreAdmin: filas de {}\nSET client_encoding = 'UTF8';\nSET standard_conforming_strings = on;\n\n",
            relation.replace(['\n', '\r'], " ")
        ),
        footer,
    })
}

/// Runs the job in a task of its own and waits for its first chunk, which tells whether the server accepted it.
async fn start(client: Client, job: Job) -> Result<Chunks> {
    let (sender, receiver) = channel(4);

    tokio::spawn(async move {
        let canceller = client.canceller();
        let outcome = tokio::select! {
            outcome = produce(&client, job, &sender) => outcome,
            // Nobody is taking the chunks any more: the query would otherwise run to its end.
            () = sender.closed() => {
                if let Err(error) = canceller.cancel().await {
                    tracing::debug!(%error, "Could not cancel an abandoned export");
                }

                return;
            }
        };

        if let Err(error) = outcome {
            // Failing only means that nobody is there to be told.
            sender.send(Err(error)).await.ok();
        }
    });

    received(receiver).await
}

/// What a task sends as a stream, once its first chunk tells that there is something to send.
pub(crate) async fn received(mut receiver: Receiver<Result<Bytes>>) -> Result<Chunks> {
    match receiver.recv().await {
        Some(Ok(first)) => {
            let rest = stream::unfold(receiver, async |mut receiver| {
                receiver.recv().await.map(|chunk| (chunk, receiver))
            });

            Ok(Box::pin(stream::once(async { Ok(first) }).chain(rest)))
        }
        Some(Err(error)) => Err(error),
        // An export with nothing at all to write: a CSV with no header and no rows.
        None => Ok(Box::pin(stream::empty())),
    }
}

/// Gathers small pieces into chunks worth sending.
struct Output<'a> {
    sender: &'a Sender<Result<Bytes>>,
    buffer: BytesMut,
}

impl<'a> Output<'a> {
    fn new(sender: &'a Sender<Result<Bytes>>) -> Self {
        Self {
            sender,
            buffer: BytesMut::with_capacity(CHUNK),
        }
    }

    async fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);

        if self.buffer.len() >= CHUNK {
            self.flush().await;
        }
    }

    async fn flush(&mut self) {
        if !self.buffer.is_empty() {
            // A closed channel is seen by the `select` that runs this.
            self.sender.send(Ok(self.buffer.split().freeze())).await.ok();
        }
    }
}

async fn produce(client: &Client, job: Job, sender: &Sender<Result<Bytes>>) -> Result<()> {
    let mut output = Output::new(sender);

    match job {
        Job::Copy { sql, bom } => {
            let mut rows = pin!(client.copy_out(&sql).await?);

            if bom {
                output.push(BOM).await;
            }

            while let Some(row) = rows.try_next().await? {
                output.push(&row).await;
            }
        }
        Job::Json { sql, lines } => {
            let mut rows = pin!(client.query_raw(&sql, std::iter::empty::<i32>()).await?);
            let mut first = true;

            while let Some(row) = rows.try_next().await? {
                let object: &str = row.try_get(0)?;

                if !lines {
                    output.push(if first { b"[\n" } else { b",\n" }).await;
                }

                output.push(object.as_bytes()).await;

                if lines {
                    output.push(b"\n").await;
                }

                first = false;
            }

            if !lines {
                output.push(if first { b"[]\n" } else { b"\n]\n" }).await;
            }
        }
        Job::Inserts {
            sql,
            params,
            header,
            footer,
        } => {
            let mut rows = pin!(client.query_raw(&sql, params.iter()).await?);
            let mut first = true;

            while let Some(row) = rows.try_next().await? {
                let statement: &str = row.try_get(0)?;

                // Only once the server has given a row is it known that it lets them be read.
                if first {
                    output.push(header.as_bytes()).await;
                    first = false;
                }

                output.push(statement.as_bytes()).await;
            }

            if first {
                output.push(header.as_bytes()).await;
            }

            output.push(footer.as_bytes()).await;
        }
    }

    output.flush().await;

    Ok(())
}
