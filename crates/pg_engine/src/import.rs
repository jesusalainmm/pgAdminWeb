//! Files into PostgreSQL: CSV into a table through `COPY`, and script files statement by statement.
//!
//! Both run on a connection the caller opens for them alone, which closes afterwards: a script changes settings, and
//! an import that is given up leaves nothing behind.

use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use bytes::Bytes;
use futures_util::{SinkExt, TryStreamExt};
use serde::Serialize;

use crate::browse::{self, Column};
use crate::connect::Client;
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_literal, quote_qualified};
use crate::sql::{Effect, Risk, Unit, units};

/// What a `COPY` is fed at a time, which is how often progress moves and a cancel is heard.
const PIECE: usize = 64 * 1024;
const MAX_RISKS: usize = 20;
const SHOWN_SQL: usize = 200;
/// The longest an error message carries of what PostgreSQL said.
const MAX_MESSAGE: usize = 1000;

/// How far an import has got, read by whoever shows it while it runs, and told to stop.
#[derive(Debug, Default)]
pub struct Progress {
    total: AtomicU64,
    done: AtomicU64,
    statements: AtomicU64,
    rows: AtomicU64,
    cancelled: AtomicBool,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Snapshot {
    /// Bytes of the file.
    pub total: u64,
    pub done: u64,
    pub statements: u64,
    /// Rows that `COPY` wrote.
    pub rows: u64,
}

impl Progress {
    pub fn new(total: usize) -> Self {
        let progress = Self::default();

        progress.total.store(total as u64, Ordering::Relaxed);

        progress
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            total: self.total.load(Ordering::Relaxed),
            done: self.done.load(Ordering::Relaxed),
            statements: self.statements.load(Ordering::Relaxed),
            rows: self.rows.load(Ordering::Relaxed),
        }
    }

    /// Stops the import before its next piece. The statement running is cancelled on the connection, by whoever holds
    /// its canceller.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    fn reach(&self, done: usize) {
        self.done.store(done as u64, Ordering::Relaxed);
    }
}

/// Why an import stopped, and where.
#[derive(Debug, Clone, Serialize)]
pub struct Failure {
    pub message: String,
    /// The line of the file, when it is known.
    pub line: Option<usize>,
    /// The statement of a script, from 1.
    pub statement: Option<usize>,
    /// Statements that ran and stayed: none when everything went in one transaction.
    pub kept: usize,
    pub cancelled: bool,
}

impl Failure {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            line: None,
            statement: None,
            kept: 0,
            cancelled: false,
        }
    }

    fn cancelled() -> Self {
        Self {
            cancelled: true,
            ..Self::new("Importación cancelada.")
        }
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        match error {
            Error::Db(db) => {
                let mut message = format!("{} (SQLSTATE {})", db.message, db.code);

                if let Some(detail) = db.detail {
                    message.push_str(&format!(" Detalle: {detail}"));
                }

                Self::new(message.chars().take(MAX_MESSAGE).collect::<String>())
            }
            other => Self::new(other.to_string()),
        }
    }
}

/// PostgreSQL's refusal, with what it says it was doing, which for a `COPY` names the line.
fn refusal(error: tokio_postgres::Error) -> Failure {
    let context = error.as_db_error().and_then(|db| db.where_()).map(str::to_owned);
    let cancelled = error
        .code()
        .is_some_and(|code| code == &tokio_postgres::error::SqlState::QUERY_CANCELED);
    let mut failure = Failure::from(Error::from(error));

    if let Some(context) = context {
        failure.line = copy_line(&context);
        failure.message = format!("{} — {context}", failure.message)
            .chars()
            .take(MAX_MESSAGE)
            .collect();
    }

    failure.cancelled = cancelled;

    failure
}

/// The `line N` of the context of a `COPY` error.
fn copy_line(context: &str) -> Option<usize> {
    let first = context.lines().next()?;
    let (_, after) = first.strip_prefix("COPY ")?.split_once(", line ")?;

    after
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()
}

/// A statement of a script that destroys data, which needs a yes before the script runs.
#[derive(Debug, Clone, Serialize)]
pub struct Risky {
    pub line: usize,
    pub sql: String,
    pub reasons: Vec<Risk>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub statements: usize,
    /// The first of the statements that destroy data.
    pub risks: Vec<Risky>,
    pub risky: usize,
    /// The script begins and ends transactions of its own.
    pub transactional: bool,
}

/// Reads a whole script before anything runs: what it would destroy, and what can't be imported at all.
pub fn analyze(script: &str, backslashes: bool) -> Result<Analysis> {
    let mut analysis = Analysis {
        statements: 0,
        risks: Vec::new(),
        risky: 0,
        transactional: false,
    };

    for unit in units(script, backslashes)? {
        let (statement, line) = match &unit {
            Unit::Statement { statement, line } | Unit::Copy { statement, line, .. } => (statement, *line),
        };

        if matches!(unit, Unit::Statement { .. })
            && let Some(reason) = statement.unsupported()
        {
            return Err(Error::Invalid(format!("Línea {line}: {reason}")));
        }

        analysis.statements += 1;
        analysis.transactional |= statement.effect() != Effect::Other;

        let reasons = statement.risks();

        if !reasons.is_empty() {
            analysis.risky += 1;

            if analysis.risks.len() < MAX_RISKS {
                analysis.risks.push(Risky {
                    line,
                    sql: statement.text.chars().take(SHOWN_SQL).collect(),
                    reasons,
                });
            }
        }
    }

    Ok(analysis)
}

/// Whether the server reads backslashes in plain strings as escapes, which decides where statements end.
pub async fn backslashes(client: &Client) -> Result<bool> {
    let conforming: String = client
        .query_one("SELECT pg_catalog.current_setting('standard_conforming_strings')", &[])
        .await?
        .get(0);

    Ok(conforming == "off")
}

/// Runs a script file in order and stops at its first error. In one transaction, an error or a cancel leaves the
/// database as it was; without one, what ran before stays.
pub async fn script(
    client: &Client,
    script: &str,
    single_transaction: bool,
    progress: &Progress,
) -> std::result::Result<Snapshot, Failure> {
    let units = units(script, backslashes(client).await?)?;

    if single_transaction
        && units.iter().any(|unit| match unit {
            Unit::Statement { statement, .. } => statement.effect() != Effect::Other,
            Unit::Copy { .. } => false,
        })
    {
        return Err(Failure::new(
            "El archivo controla sus propias transacciones (BEGIN, COMMIT…): desactiva «Todo en una transacción».",
        ));
    }

    client
        .batch_execute("SET statement_timeout = 0")
        .await
        .map_err(refusal)?;

    if single_transaction {
        client.batch_execute("BEGIN").await.map_err(refusal)?;
    }

    for (number, unit) in units.iter().enumerate() {
        let (text, line) = match unit {
            Unit::Statement { statement, line } | Unit::Copy { statement, line, .. } => (statement.text, *line),
        };
        let at = |mut failure: Failure| {
            failure.statement = Some(number + 1);
            // A `COPY` counts the lines of its own rows, which start after the statement.
            failure.line = Some(failure.line.map_or(line, |row| line + row));
            failure.kept = if single_transaction { 0 } else { number };

            failure
        };

        if progress.is_cancelled() {
            return Err(at(Failure::cancelled()));
        }

        progress.reach(text.as_ptr() as usize - script.as_ptr() as usize);

        match unit {
            Unit::Statement { .. } => one(client, text).await.map_err(refusal).map_err(&at)?,
            Unit::Copy { data, .. } => {
                let start = data.as_ptr() as usize - script.as_ptr() as usize;
                let rows = feed(client, text, data.as_bytes(), start, progress)
                    .await
                    .map_err(&at)?;

                progress.rows.fetch_add(rows, Ordering::Relaxed);
            }
        }

        progress.statements.fetch_add(1, Ordering::Relaxed);
    }

    if single_transaction {
        client.batch_execute("COMMIT").await.map_err(refusal)?;
    }

    progress.reach(script.len());

    Ok(progress.snapshot())
}

/// Runs one statement of a file by the extended protocol, which refuses a second one in the same text. Should the
/// server ever read the file differently than it was split, as after `SET standard_conforming_strings = off`, nothing
/// runs unseen, unconfirmed or outside the transaction.
async fn one(client: &Client, statement: &str) -> std::result::Result<(), tokio_postgres::Error> {
    let parameters = std::iter::empty::<(i32, tokio_postgres::types::Type)>();
    let mut rows = pin!(client.query_typed_raw(statement, parameters).await?);

    while rows.try_next().await?.is_some() {}

    Ok(())
}

/// Sends the rows of one `COPY … FROM STDIN`, `from` being where they start in the file.
async fn feed(
    client: &Client,
    statement: &str,
    data: &[u8],
    from: usize,
    progress: &Progress,
) -> std::result::Result<u64, Failure> {
    let mut sink = pin!(client.copy_in::<_, Bytes>(statement).await.map_err(refusal)?);
    let mut sent = 0;

    for piece in data.chunks(PIECE) {
        // Dropping the sink unfinished aborts the `COPY`.
        if progress.is_cancelled() {
            return Err(Failure::cancelled());
        }

        sink.send(Bytes::copy_from_slice(piece)).await.map_err(refusal)?;
        sent += piece.len();
        progress.reach(from + sent);
    }

    sink.finish().await.map_err(refusal)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Encoding {
    #[default]
    Utf8,
    Latin1,
    Windows1252,
}

impl Encoding {
    fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF8",
            Self::Latin1 => "LATIN1",
            Self::Windows1252 => "WIN1252",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CsvImport {
    pub schema: String,
    pub table: String,
    /// For each field of the file, in order, the column it fills; `None` leaves the field out.
    pub columns: Vec<Option<String>>,
    /// The first line names the fields.
    pub header: bool,
    pub delimiter: char,
    /// The unquoted text that stands for `NULL`.
    pub null: String,
    pub encoding: Encoding,
    /// Empties the table first, in the same transaction.
    pub truncate: bool,
}

impl CsvImport {
    fn options(&self) -> Result<String> {
        if !self.delimiter.is_ascii() || matches!(self.delimiter, '\n' | '\r' | '"' | '\0' | '\\') {
            return Err(Error::Invalid("Ese separador no se admite.".to_owned()));
        }

        Ok(format!(
            "WITH (FORMAT csv, HEADER {}, DELIMITER {}, NULL {}, ENCODING '{}')",
            self.header,
            quote_literal(&self.delimiter.to_string())?,
            quote_literal(&self.null)?,
            self.encoding.name()
        ))
    }
}

/// Loads a CSV file into a table, all of it or none, and returns how many rows it wrote.
pub async fn csv(
    client: &Client,
    import: &CsvImport,
    mut data: &[u8],
    progress: &Progress,
) -> std::result::Result<u64, Failure> {
    let table = browse::describe(client, &import.schema, &import.table)
        .await?
        .filter(|table| table.writable)
        .ok_or_else(|| Failure::new("Solo se puede importar CSV en una tabla."))?;
    let options = import.options()?;
    let mut targets: Vec<&Column> = Vec::new();

    for name in import.columns.iter().flatten() {
        let column = table
            .columns
            .iter()
            .find(|column| &column.name == name)
            .ok_or_else(|| Failure::new(format!("La tabla no tiene la columna {name}.")))?;

        if column.generated {
            return Err(Failure::new(format!(
                "La columna {name} la calcula PostgreSQL: no admite valores."
            )));
        }

        if targets.iter().any(|known| known.name == column.name) {
            return Err(Failure::new(format!("La columna {name} está elegida dos veces.")));
        }

        targets.push(column);
    }

    if targets.is_empty() {
        return Err(Failure::new("Elige al menos una columna que importar."));
    }

    // A byte order mark would otherwise be part of the first value of a file without a header.
    if import.encoding == Encoding::Utf8 {
        data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    }

    let relation = quote_qualified(&import.schema, &import.table)?;
    let names = targets
        .iter()
        .map(|column| quote_ident(&column.name))
        .collect::<Result<Vec<_>>>()?
        .join(", ");

    client
        .batch_execute("SET statement_timeout = 0; BEGIN")
        .await
        .map_err(refusal)?;

    if import.truncate {
        client
            .batch_execute(&format!("TRUNCATE {relation}"))
            .await
            .map_err(refusal)?;
    }

    let rows = if import.columns.iter().all(Option::is_some) {
        let copy = format!("COPY {relation} ({names}) FROM STDIN {options}");

        feed(client, &copy, data, 0, progress).await?
    } else {
        // `COPY` takes every field of the file, so the ones left out go through a table of their own.
        let fields = import
            .columns
            .iter()
            .enumerate()
            .map(|(position, column)| match column {
                Some(name) => {
                    let found = targets.iter().find(|target| &target.name == name);
                    let data_type = found.map_or("text", |column| column.data_type.as_str());

                    Ok(format!("{} {data_type}", quote_ident(name)?))
                }
                None => Ok(format!("pgweb_skipped_{position} text")),
            })
            .collect::<Result<Vec<_>>>()?
            .join(", ");
        // `COPY` writes identity columns as the file says; an `INSERT` has to ask to.
        let overriding = if targets.iter().any(|column| column.identity == Some("always")) {
            "OVERRIDING SYSTEM VALUE "
        } else {
            ""
        };

        client
            .batch_execute(&format!("CREATE TEMP TABLE pgweb_import ({fields}) ON COMMIT DROP"))
            .await
            .map_err(refusal)?;
        feed(
            client,
            &format!("COPY pg_temp.pgweb_import FROM STDIN {options}"),
            data,
            0,
            progress,
        )
        .await?;
        client
            .execute(
                &format!("INSERT INTO {relation} ({names}) {overriding}SELECT {names} FROM pg_temp.pgweb_import"),
                &[],
            )
            .await
            .map_err(refusal)?
    };

    if progress.is_cancelled() {
        return Err(Failure::cancelled());
    }

    advance_sequences(client, &relation, &targets).await?;
    client.batch_execute("COMMIT").await.map_err(refusal)?;
    progress.rows.store(rows, Ordering::Relaxed);
    progress.reach(data.len());

    Ok(rows)
}

/// The sequence of a column that was given values moves past them, so that the next row doesn't collide. A login
/// without the privilege keeps the rows and the sequence as they are.
async fn advance_sequences(client: &Client, relation: &str, columns: &[&Column]) -> std::result::Result<(), Failure> {
    for column in columns {
        let name = quote_ident(&column.name)?;
        let sequence: Option<String> = client
            .query_one(
                "SELECT pg_catalog.pg_get_serial_sequence($1, $2)",
                &[&relation, &column.name],
            )
            .await
            .map_err(refusal)?
            .get(0);
        let Some(sequence) = sequence else {
            continue;
        };
        let advance = format!(
            "SELECT pg_catalog.setval($1::text::regclass, max({name})) FROM {relation}
             HAVING max({name}) > COALESCE(pg_catalog.pg_sequence_last_value($1::text::regclass), 0)"
        );

        client
            .batch_execute("SAVEPOINT pgweb_sequence")
            .await
            .map_err(refusal)?;

        let undo = match client.execute(&advance, &[&sequence]).await {
            Ok(_) => "RELEASE SAVEPOINT pgweb_sequence",
            Err(error) => {
                tracing::debug!(%error, "Could not advance a sequence after an import");

                "ROLLBACK TO SAVEPOINT pgweb_sequence; RELEASE SAVEPOINT pgweb_sequence"
            }
        };

        client.batch_execute(undo).await.map_err(refusal)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_of_a_copy_error_is_read_from_its_context() {
        assert_eq!(copy_line("COPY pedidos, line 5, column total: \"x\""), Some(5));
        assert_eq!(copy_line("SQL function \"f\", line 3"), None);
    }

    #[test]
    fn a_script_says_what_it_destroys_before_it_runs() {
        let analysis = analyze(
            "BEGIN;\nDROP TABLE t;\nDELETE FROM u;\nINSERT INTO t VALUES (1);\nCOMMIT",
            false,
        )
        .unwrap();

        assert_eq!(analysis.statements, 5);
        assert_eq!(analysis.risky, 2);
        assert_eq!(analysis.risks[0].line, 2);
        assert!(analysis.transactional);
        assert!(analyze("COPY t TO STDOUT", false).is_err());
    }
}
