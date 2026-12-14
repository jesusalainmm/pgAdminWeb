//! The editor's connection: one of its own per tab, so a transaction started in one run is still open in the next,
//! a statement can be cancelled while it runs, and what the server says beside its answers is kept.

use std::pin::pin;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use futures_util::TryStreamExt;
use serde::Serialize;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_postgres::types::{Kind as TypeKind, Type};
use tokio_postgres::{SimpleQueryMessage, SimpleQueryRow, Statement as Prepared};

use super::editable::{self, Editable};
use super::script::{Effect, Statement, redact, split};
use crate::browse;
use crate::connect::{Canceller, Client, Notice, connect_with_notices};
use crate::edit::{self, Change, Value};
use crate::error::{DbError, Error, Result};
use crate::export::Context;
use crate::params::ConnectionParams;

pub const DEFAULT_ROWS: usize = 200;
/// The most rows of one result that are sent.
pub const MAX_ROWS: usize = 1000;
/// The longest script, in bytes.
pub const MAX_SCRIPT: usize = 1 << 20;
const MAX_STATEMENTS: usize = 200;
const MAX_CELL: usize = 10_000;
/// What the rows of one run may weigh together.
const MAX_BYTES: usize = 8 << 20;
const MAX_NOTICES: usize = 100;
/// The start of a statement, to tell the results apart.
const MAX_SHOWN_SQL: usize = 300;
const CURSOR: &str = "pgweb_editor_cursor";
/// A transaction left open by a tab nobody is looking at holds its locks; past this the server ends it.
const IDLE_IN_TRANSACTION: &str = "15min";
/// How long an edit of a cell waits for a row another transaction has locked.
const EDIT_LOCK_TIMEOUT: &str = "5s";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TransactionState {
    Idle,
    Active,
    /// An error left the transaction open and useless until it is rolled back.
    Failed,
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Rows sent per result.
    pub rows: usize,
    /// `statement_timeout`, for each statement. `None` leaves the one the connection, role or profile has.
    pub timeout: Option<Duration>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultColumn {
    pub name: String,
    /// Known for queries, which are described before they run.
    pub data_type: Option<String>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatementResult {
    /// The start of the statement.
    pub sql: String,
    /// Its first keyword, upper case.
    pub verb: String,
    /// Empty for a statement that returns no rows.
    pub columns: Vec<ResultColumn>,
    pub rows: Vec<Vec<Option<String>>>,
    /// The `[row, column]` cells whose value was cut.
    pub truncated: Vec<[usize; 2]>,
    /// There were more rows than `rows` holds.
    pub has_more: bool,
    /// How many rows there were, when the whole result was gone through.
    pub total: Option<u64>,
    /// Rows written by a statement that returns none.
    pub affected: Option<u64>,
    pub duration_ms: u64,
    pub notices: Vec<Notice>,
    /// The position is in characters of the whole script, from 1.
    pub error: Option<DbError>,
    /// Set when the rows can be edited where they are shown.
    pub editable: Option<Editable>,
}

/// A cell changed on a result: which row of which table, and what to read back from it.
#[derive(Debug)]
pub struct CellChange {
    pub schema: String,
    pub table: String,
    /// The values of the table's key columns, as the result shows them.
    pub key: Vec<String>,
    pub column: String,
    /// `None` stores NULL.
    pub value: Option<String>,
    /// The columns of the table whose values are wanted afterwards.
    pub returning: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    /// What the columns asked for hold now, cut like the cells of a result.
    pub values: Vec<Option<String>>,
    /// The positions of `values` that were cut.
    pub truncated: Vec<usize>,
    pub transaction: TransactionState,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub results: Vec<StatementResult>,
    /// Statements left unrun after one failed.
    pub skipped: usize,
    pub transaction: TransactionState,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Explanation {
    /// The plan as PostgreSQL writes it in JSON. `None` when it refused.
    pub plan: Option<String>,
    /// The statement was run to measure it, and then undone.
    pub analyzed: bool,
    pub notices: Vec<Notice>,
    pub error: Option<DbError>,
    pub transaction: TransactionState,
}

struct Connection {
    client: Client,
    notices: UnboundedReceiver<Notice>,
    /// Whether the `statement_timeout` in force is one a run asked for.
    timed: bool,
}

pub struct EditorSession {
    database: String,
    canceller: Canceller,
    /// Whether the server reads backslashes in plain strings as escapes, which decides where statements end.
    backslashes: bool,
    state: Mutex<TransactionState>,
    last_used: Mutex<Instant>,
    connection: tokio::sync::Mutex<Connection>,
}

impl EditorSession {
    pub async fn open(params: &ConnectionParams) -> Result<Self> {
        let (client, notices) = connect_with_notices(params).await?;

        client
            .batch_execute(&format!(
                "SET idle_in_transaction_session_timeout = '{IDLE_IN_TRANSACTION}'"
            ))
            .await?;

        let conforming: String = client
            .query_one("SELECT pg_catalog.current_setting('standard_conforming_strings')", &[])
            .await?
            .get(0);

        Ok(Self {
            database: params.dbname.clone(),
            canceller: client.canceller(),
            backslashes: conforming == "off",
            state: Mutex::new(TransactionState::Idle),
            last_used: Mutex::new(Instant::now()),
            connection: tokio::sync::Mutex::new(Connection {
                client,
                notices,
                timed: false,
            }),
        })
    }

    pub fn database(&self) -> &str {
        &self.database
    }

    pub fn state(&self) -> TransactionState {
        *lock(&self.state)
    }

    pub fn idle_for(&self) -> Duration {
        lock(&self.last_used).elapsed()
    }

    pub fn is_running(&self) -> bool {
        self.connection.try_lock().is_err()
    }

    /// The server closed the connection: an idle transaction timed out, or it restarted.
    pub fn is_closed(&self) -> bool {
        self.connection
            .try_lock()
            .is_ok_and(|connection| connection.client.is_closed())
    }

    /// The statements of `script`, read as this server reads them.
    pub fn statements<'a>(&self, script: &'a str) -> Vec<Statement<'a>> {
        split(script, self.backslashes)
    }

    /// `script` with the passwords it sets blanked out, for keeping.
    pub fn redacted(&self, script: &str) -> String {
        redact(script, self.backslashes)
    }

    /// Asks the server to stop the statement that is running, if any.
    /// What a query run here is read with, to read the same when it is exported on another connection. `None` while
    /// something else runs, or in a failed transaction: the connection then has no more to say than its defaults.
    pub async fn export_context(&self) -> Option<Context> {
        let connection = self.connection.try_lock().ok()?;

        if self.state() == TransactionState::Failed {
            return None;
        }

        let row = connection
            .client
            .query_one(
                "SELECT pg_catalog.current_setting('search_path'), current_user::text,
                        pg_catalog.current_setting('TimeZone')",
                &[],
            )
            .await
            .ok()?;

        Some(Context {
            search_path: Some(row.get(0)),
            role: Some(row.get(1)),
            time_zone: Some(row.get(2)),
        })
    }

    pub async fn cancel(&self) -> Result<()> {
        self.canceller.cancel().await
    }

    /// The plan of one statement. With `analyze` it is run to measure it, and undone: whatever it writes is rolled back
    /// (sequences still advance). An open transaction is left as it was, also when the statement is refused. `None`
    /// when this tab is already running something.
    pub async fn explain(&self, script: &str, analyze: bool, timeout: Option<Duration>) -> Result<Option<Explanation>> {
        if script.len() > MAX_SCRIPT {
            return Err(Error::Invalid("El script supera 1 MB.".to_owned()));
        }

        let Ok(mut connection) = self.connection.try_lock() else {
            return Ok(None);
        };
        let statements = self.statements(script);
        let [statement] = statements.as_slice() else {
            return Err(Error::Invalid(
                "EXPLAIN analiza una sola sentencia: selecciona una.".to_owned(),
            ));
        };

        if statement.verb() == "EXPLAIN" {
            return Err(Error::Invalid(
                "Selecciona la sentencia sin EXPLAIN: el botón ya lo añade.".to_owned(),
            ));
        }

        if let Some(reason) = statement.unsupported() {
            return Err(Error::Invalid(reason.to_owned()));
        }

        let state = self.state();

        if state == TransactionState::Failed {
            return Err(Error::Invalid(
                "La transacción tiene un error: haz ROLLBACK antes.".to_owned(),
            ));
        }

        *lock(&self.last_used) = Instant::now();
        connection.limit_time(timeout, state).await?;
        connection.drain();

        let outcome = connection.explain(statement.text, analyze, state).await;
        let (plan, error) = match outcome {
            Ok(plan) => (Some(plan), None),
            Err(error) => (None, Some(placed(error, statement.offset))),
        };
        // Whatever happened, what was wrapped around it put the transaction back as it was.
        let state = if connection.client.is_closed() {
            TransactionState::Idle
        } else {
            state
        };

        *lock(&self.state) = state;
        *lock(&self.last_used) = Instant::now();

        Ok(Some(Explanation {
            plan,
            analyzed: analyze,
            notices: connection.drain(),
            error,
            transaction: state,
        }))
    }

    /// Runs a script statement by statement, as `psql` does: each on its own unless a `BEGIN` joins them, and none
    /// after the first that fails. `None` when this tab is already running one.
    pub async fn run(&self, script: &str, limits: Limits) -> Result<Option<Report>> {
        if script.len() > MAX_SCRIPT {
            return Err(Error::Invalid("El script supera 1 MB.".to_owned()));
        }

        let Ok(mut connection) = self.connection.try_lock() else {
            return Ok(None);
        };
        let statements = self.statements(script);

        if statements.len() > MAX_STATEMENTS {
            return Err(Error::Invalid(format!(
                "El script tiene más de {MAX_STATEMENTS} sentencias."
            )));
        }

        if let Some(reason) = statements.iter().find_map(Statement::unsupported) {
            return Err(Error::Invalid(reason.to_owned()));
        }

        *lock(&self.last_used) = Instant::now();

        let mut state = self.state();

        // A failed transaction refuses everything but its end, this too.
        if state != TransactionState::Failed {
            connection.limit_time(limits.timeout, state).await?;
        }

        // Notices from that, or left from before, belong to no statement.
        connection.drain();

        let rows = limits.rows.clamp(1, MAX_ROWS);
        let mut budget = MAX_BYTES;
        let mut results = Vec::new();

        for statement in &statements {
            let started = Instant::now();
            let mut result = StatementResult {
                sql: statement.text.chars().take(MAX_SHOWN_SQL).collect(),
                verb: statement.verb(),
                ..StatementResult::default()
            };
            let outcome = if statement.is_query() {
                let alone = state == TransactionState::Idle;

                connection.query(statement, rows, alone, &mut budget, &mut result).await
            } else {
                connection.execute(statement.text, rows, &mut budget, &mut result).await
            };

            result.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            result.notices = connection.drain();

            if let Err(error) = outcome {
                result.error = Some(placed(error, statement.offset));
            }

            let failure = result.error.as_ref().map(|error| error.code.as_str());

            state = if connection.client.is_closed() {
                TransactionState::Idle
            } else {
                next_state(state, statement.effect(), failure)
            };
            *lock(&self.state) = state;

            let failed = result.error.is_some();

            results.push(result);

            if failed {
                break;
            }
        }

        *lock(&self.last_used) = Instant::now();

        Ok(Some(Report {
            skipped: statements.len() - results.len(),
            results,
            transaction: state,
        }))
    }

    /// Changes one cell of a row a query showed, on this same connection: with the settings and role the session
    /// has, which decide how its values are read, and inside its transaction if one is open. Exactly one row is
    /// written or none. `None` while something else is running here.
    pub async fn change(&self, change: CellChange) -> Result<Option<Changed>> {
        let Ok(mut connection) = self.connection.try_lock() else {
            return Ok(None);
        };
        let state = self.state();

        if state == TransactionState::Failed {
            return Err(Error::Invalid(
                "La transacción está en error: ejecuta ROLLBACK antes de editar.".to_owned(),
            ));
        }

        *lock(&self.last_used) = Instant::now();

        let written = connection.change(&change, state).await;

        // What a trigger had to say belongs to no statement of the next run.
        connection.drain();

        if connection.client.is_closed() {
            *lock(&self.state) = TransactionState::Idle;
        }

        let mut truncated = Vec::new();
        let values = written?
            .into_iter()
            .enumerate()
            .map(|(position, value)| {
                value.map(|mut text| {
                    if let Some((cut, _)) = text.char_indices().nth(MAX_CELL) {
                        text.truncate(cut);
                        truncated.push(position);
                    }

                    text
                })
            })
            .collect();

        Ok(Some(Changed {
            values,
            truncated,
            transaction: self.state(),
        }))
    }
}

impl Connection {
    fn drain(&mut self) -> Vec<Notice> {
        let mut notices = Vec::new();

        while let Ok(notice) = self.notices.try_recv() {
            if notices.len() < MAX_NOTICES {
                notices.push(notice);
            }
        }

        notices
    }

    /// The update of a cell, in a transaction of its own or behind a savepoint of the person's, so that a
    /// refusal, or a key that turns out to name several rows, leaves everything as it was.
    async fn change(&mut self, change: &CellChange, state: TransactionState) -> Result<Vec<Option<String>>> {
        let (open, keep, undo) = if state == TransactionState::Idle {
            ("BEGIN", "COMMIT", "ROLLBACK")
        } else {
            (
                "SAVEPOINT pgweb_edit",
                "RELEASE SAVEPOINT pgweb_edit",
                "ROLLBACK TO SAVEPOINT pgweb_edit; RELEASE SAVEPOINT pgweb_edit",
            )
        };
        let waited: String = self
            .client
            .query_one("SELECT pg_catalog.current_setting('lock_timeout')", &[])
            .await?
            .get(0);

        self.client.batch_execute(open).await?;

        match self.write(change, &waited).await {
            Ok(values) => {
                self.client.batch_execute(keep).await?;

                Ok(values)
            }
            Err(error) => {
                self.client.batch_execute(undo).await?;

                Err(error)
            }
        }
    }

    async fn write(&mut self, change: &CellChange, waited: &str) -> Result<Vec<Option<String>>> {
        const SET_WAIT: &str = "SELECT pg_catalog.set_config('lock_timeout', $1, true)";

        self.client.execute(SET_WAIT, &[&EDIT_LOCK_TIMEOUT]).await?;

        let table = browse::describe(&self.client, &change.schema, &change.table)
            .await?
            .filter(|table| table.writable && table.editable())
            .ok_or_else(|| Error::Invalid("Esa tabla ya no se puede editar.".to_owned()))?;
        let changes = [Change {
            column: change.column.clone(),
            value: change.value.clone().map_or(Value::Null, Value::Text),
        }];
        let mut rows = edit::change_returning(
            &self.client,
            &change.schema,
            &change.table,
            &table,
            &change.key,
            &changes,
            &change.returning,
        )
        .await?;

        // A savepoint that is released keeps the setting, so it goes back to what the person had.
        self.client.execute(SET_WAIT, &[&waited]).await?;

        match rows.len() {
            1 => Ok(rows.remove(0)),
            0 => Err(Error::Invalid(
                "La fila ya no existe, o su clave cambió: vuelve a ejecutar la consulta.".to_owned(),
            )),
            // A table with inheritance children: its key isn't unique across them.
            _ => Err(Error::Invalid(
                "La clave identifica más de una fila, así que no se cambió nada.".to_owned(),
            )),
        }
    }

    /// Whether the result of a query that just ran can be edited. Failing to find out never spoils the result,
    /// nor the transaction it ran in.
    async fn editable(&mut self, described: &Prepared, alone: bool) -> Result<Option<Editable>> {
        if alone {
            return Ok(editable::of(&self.client, described).await.unwrap_or_default());
        }

        self.client.batch_execute("SAVEPOINT pgweb_edit").await?;

        let found = editable::of(&self.client, described).await;
        let undo = if found.is_ok() {
            "RELEASE SAVEPOINT pgweb_edit"
        } else {
            "ROLLBACK TO SAVEPOINT pgweb_edit; RELEASE SAVEPOINT pgweb_edit"
        };

        self.client.batch_execute(undo).await?;

        Ok(found.unwrap_or_default())
    }

    async fn limit_time(&mut self, timeout: Option<Duration>, state: TransactionState) -> Result<()> {
        let sql = match timeout {
            Some(timeout) => format!("SET statement_timeout = {}", timeout.as_millis()),
            // Only what an earlier run set is undone: a `SET` the person wrote stays.
            None if self.timed => "RESET statement_timeout".to_owned(),
            None => return Ok(()),
        };

        self.client.batch_execute(&sql).await?;
        // A `RESET` inside a transaction is undone with it, so it only counts as done outside one.
        self.timed = timeout.is_some() || state != TransactionState::Idle;

        Ok(())
    }

    async fn explain(&mut self, sql: &str, analyze: bool, state: TransactionState) -> Result<String> {
        let options = if analyze {
            "FORMAT JSON, ANALYZE, BUFFERS"
        } else {
            "FORMAT JSON"
        };
        let prefix = format!("EXPLAIN ({options}) ");
        let explain = format!("{prefix}{sql}");
        // Inside the person's transaction a savepoint keeps a refusal from spoiling it; outside one, only running the
        // statement needs something to take back.
        let wrap = match state {
            TransactionState::Idle if !analyze => None,
            TransactionState::Idle => Some(("BEGIN", "ROLLBACK")),
            _ => Some((
                "SAVEPOINT pgweb_explain",
                "ROLLBACK TO SAVEPOINT pgweb_explain; RELEASE SAVEPOINT pgweb_explain",
            )),
        };

        if let Some((open, _)) = wrap {
            self.client.batch_execute(open).await?;
        }

        let planned = self.plan(&explain).await;

        if let Some((_, undo)) = wrap {
            self.client.batch_execute(undo).await?;
        }

        planned.map_err(|error| unprefixed(error, prefix.len()))
    }

    async fn plan(&mut self, explain: &str) -> Result<String> {
        // Preparing first: it refuses a text holding a second statement, which could commit what `ANALYZE` changed.
        self.client.prepare(explain).await?;

        let messages = self.client.simple_query(explain).await?;
        let plan = messages.iter().find_map(|message| match message {
            SimpleQueryMessage::Row(row) => row.get(0).map(str::to_owned),
            _ => None,
        });

        plan.ok_or_else(|| Error::Invalid("PostgreSQL no devolvió ningún plan.".to_owned()))
    }

    /// Runs one statement as it is, keeping the first rows it returns and counting the rest.
    async fn execute(
        &mut self,
        sql: &str,
        limit: usize,
        budget: &mut usize,
        result: &mut StatementResult,
    ) -> Result<()> {
        let mut stream = pin!(self.client.simple_query_raw(sql).await?);
        let mut seen = 0_u64;

        while let Some(message) = stream.try_next().await? {
            match message {
                SimpleQueryMessage::RowDescription(columns) => {
                    result.columns = columns
                        .iter()
                        .map(|column| ResultColumn {
                            name: column.name().to_owned(),
                            data_type: None,
                        })
                        .collect();
                }
                SimpleQueryMessage::Row(row) => {
                    seen += 1;
                    keep(result, &row, limit, budget);
                }
                SimpleQueryMessage::CommandComplete(count) => {
                    let writes = ["INSERT", "UPDATE", "DELETE", "MERGE", "COPY", "WITH", "SELECT"];

                    result.affected = writes.contains(&result.verb.as_str()).then_some(count);
                }
                _ => {}
            }
        }

        if result.has_more {
            result.total = Some(seen);
        }

        Ok(())
    }

    /// Runs a query through a cursor, so a large result is not all brought over. `alone` is outside a transaction
    /// block, where it gets one of its own for the cursor to live in.
    async fn query(
        &mut self,
        statement: &Statement<'_>,
        limit: usize,
        alone: bool,
        budget: &mut usize,
        result: &mut StatementResult,
    ) -> Result<()> {
        // Names and types, without running anything.
        let described = self.client.prepare(statement.text).await?;

        result.columns = described
            .columns()
            .iter()
            .map(|column| ResultColumn {
                name: column.name().to_owned(),
                data_type: Some(type_name(column.type_())),
            })
            .collect();

        if alone {
            self.client.batch_execute("BEGIN").await?;

            let fetched = self.fetch(statement, limit, budget, result).await;
            let end = if fetched.is_ok() { "COMMIT" } else { "ROLLBACK" };
            let ended = self.client.batch_execute(end).await;

            fetched?;
            ended?;
        } else {
            self.fetch(statement, limit, budget, result).await?;
        }

        if statement.reads_one_table() {
            result.editable = self.editable(&described, alone).await?;
        }

        Ok(())
    }

    async fn fetch(
        &mut self,
        statement: &Statement<'_>,
        limit: usize,
        budget: &mut usize,
        result: &mut StatementResult,
    ) -> Result<()> {
        let prefix = format!("DECLARE {CURSOR} NO SCROLL CURSOR FOR ");

        self.client
            .batch_execute(&format!("{prefix}{}", statement.text))
            .await
            .map_err(|error| unprefixed(error.into(), prefix.len()))?;

        // One more than is shown, to know whether there are more.
        let ahead = limit + 1;
        let mut fetched = StatementResult::default();
        let mut stream = pin!(
            self.client
                .simple_query_raw(&format!("FETCH FORWARD {ahead} FROM {CURSOR}"))
                .await?
        );
        let mut seen = 0_u64;

        while let Some(message) = stream.try_next().await? {
            if let SimpleQueryMessage::Row(row) = message {
                seen += 1;
                keep(&mut fetched, &row, limit, budget);
            }
        }

        result.rows = fetched.rows;
        result.truncated = fetched.truncated;
        result.has_more = fetched.has_more;

        // The rest runs too, without coming over, when a function may be called for each row: stopping at what is
        // shown would call it for some rows and not others. A query without parentheses calls none.
        if result.has_more && statement.has_parentheses() {
            let messages = self
                .client
                .simple_query(&format!("MOVE FORWARD ALL IN {CURSOR}"))
                .await?;
            let moved = messages.iter().find_map(|message| match message {
                SimpleQueryMessage::CommandComplete(count) => Some(*count),
                _ => None,
            });

            result.total = moved.map(|moved| seen + moved);
        }

        self.client.batch_execute(&format!("CLOSE {CURSOR}")).await?;

        Ok(())
    }
}

/// Keeps the row if there is room for it, cutting the values that are too long to show.
fn keep(result: &mut StatementResult, row: &SimpleQueryRow, limit: usize, budget: &mut usize) {
    if result.rows.len() >= limit || *budget == 0 {
        result.has_more = true;
        return;
    }

    let index = result.rows.len();
    let mut cells = Vec::with_capacity(row.len());

    for position in 0..row.len() {
        let cell = row.get(position).map(|text| {
            let cut = text.char_indices().nth(MAX_CELL);

            if cut.is_some() {
                result.truncated.push([index, position]);
            }

            text[..cut.map_or(text.len(), |(at, _)| at)].to_owned()
        });

        *budget = budget.saturating_sub(cell.as_ref().map_or(0, String::len) + 8);
        cells.push(cell);
    }

    result.rows.push(cells);
}

fn type_name(data_type: &Type) -> String {
    match data_type.kind() {
        TypeKind::Array(element) => format!("{}[]", element.name()),
        _ => data_type.name().to_owned(),
    }
}

/// The position counted from the start of the statement, not of the `DECLARE` in front of it.
fn unprefixed(error: Error, prefix: usize) -> Error {
    match error {
        Error::Db(mut db) => {
            db.position = db
                .position
                .map(|position| position.saturating_sub(u32::try_from(prefix).unwrap_or(0)));
            Error::Db(db)
        }
        other => other,
    }
}

/// The error as it is shown: its position within the whole script, and a lost connection as one too.
fn placed(error: Error, offset: usize) -> DbError {
    match error {
        Error::Db(mut db) => {
            db.position = db
                .position
                .map(|position| position.saturating_add(u32::try_from(offset).unwrap_or(u32::MAX)));
            db
        }
        other => DbError {
            message: other.to_string(),
            code: "08006".to_owned(),
            detail: None,
            hint: None,
            position: None,
        },
    }
}

/// The transaction after a statement: `failure` is the SQLSTATE when it didn't succeed.
fn next_state(state: TransactionState, effect: Effect, failure: Option<&str>) -> TransactionState {
    use TransactionState::{Active, Failed, Idle};

    match (effect, failure) {
        (Effect::Begins, None) | (Effect::Recovers, None) => Active,
        (Effect::Ends { chained }, None) => {
            if chained {
                Active
            } else {
                Idle
            }
        }
        // A `COMMIT` that fails rolls back; one that PostgreSQL couldn't even read leaves the transaction failed.
        (Effect::Ends { .. }, Some(code)) if code != "42601" => Idle,
        (_, Some(_)) if state == Active => Failed,
        _ => state,
    }
}

/// A panic while holding these locks leaves the data usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::TransactionState::{Active, Failed, Idle};
    use super::*;

    #[test]
    fn the_transaction_follows_what_ran_and_whether_it_failed() {
        let begins = Effect::Begins;
        let ends = Effect::Ends { chained: false };
        let other = Effect::Other;

        assert_eq!(next_state(Idle, begins, None), Active);
        assert_eq!(next_state(Idle, begins, Some("42601")), Idle);
        assert_eq!(next_state(Idle, other, Some("42P01")), Idle);
        assert_eq!(next_state(Active, other, Some("42P01")), Failed);
        assert_eq!(next_state(Failed, other, Some("25P02")), Failed);
        assert_eq!(next_state(Failed, ends, None), Idle);
        assert_eq!(next_state(Active, ends, None), Idle);
        assert_eq!(next_state(Active, Effect::Ends { chained: true }, None), Active);
        assert_eq!(next_state(Failed, Effect::Recovers, None), Active);
        assert_eq!(next_state(Failed, Effect::Recovers, Some("3B001")), Failed);
        // A deferred constraint refuses the commit and the transaction is gone; a typo doesn't end it.
        assert_eq!(next_state(Active, ends, Some("23503")), Idle);
        assert_eq!(next_state(Active, ends, Some("42601")), Failed);
    }

    #[test]
    fn positions_are_counted_from_the_start_of_the_script() {
        let error = |position| {
            Error::Db(DbError {
                message: String::new(),
                code: "42601".to_owned(),
                detail: None,
                hint: None,
                position,
            })
        };

        assert_eq!(placed(unprefixed(error(Some(50)), 40), 100).position, Some(110));
        assert_eq!(placed(error(None), 100).position, None);
    }
}
