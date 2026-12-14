//! Running what was typed in the SQL editor.

use std::sync::Arc;
use std::time::Duration;

use laravel::config::Section;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use pg_engine::Error;
use pg_engine::sql::{DEFAULT_ROWS, Limits, Report, Risk};
use serde::{Deserialize, Serialize};

use crate::audit::{self, Actor};
use crate::config::pgweb::Pgweb;
use crate::connections::{self, Connections, describe, tab_id};
use crate::http::postgres::message;
use crate::models::{QueryHistory, Run as HistoryRun};

/// The longest a statement may be given from the editor.
const MAX_SECONDS: u64 = 600;
const SHOWN_SQL: usize = 200;

#[laravel::input]
#[validate(anyone)]
pub struct RunForm {
    /// The script and how to run it, as one JSON text: as a field of its own, the blanks around the script
    /// would be trimmed and the positions of errors would point elsewhere.
    #[validate(required, label = "consulta")]
    pub payload: String,
}

#[derive(Deserialize)]
struct Run {
    tab: String,
    sql: String,
    /// Rows shown per result.
    #[serde(default)]
    limit: Option<usize>,
    /// Seconds each statement may take. Left out, whatever the connection has.
    #[serde(default)]
    timeout: Option<u64>,
    /// The statements that destroy data were shown to the person, who said yes.
    #[serde(default)]
    confirmed: bool,
}

/// A statement that needs a yes before it runs.
#[derive(Serialize)]
pub struct Risky {
    /// Its place in the script, from 1.
    number: usize,
    sql: String,
    reasons: Vec<Risk>,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Reply {
    /// Nothing ran.
    Confirm { statements: Vec<Risky> },
    /// This tab is still running a script.
    Busy,
    Done {
        #[serde(flatten)]
        report: Report,
        /// The connection that held this tab's transaction was closed, and the transaction with it.
        #[serde(rename = "lostTransaction")]
        lost_transaction: bool,
    },
    /// The script wasn't run, and why.
    Refused { error: String },
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    config: Section<Pgweb>,
    Params(database): Params<String>,
    input: ValidRequest<RunForm>,
) -> laravel::Result<Json<Reply>> {
    let run: Run = serde_json::from_str(&input.payload).map_err(|_| laravel::abort(422))?;
    let tab = tab_id(&run.tab)?;
    let active = connections.on_database(&session, &database).await?;
    let editor = match active.editor(tab, &database).await {
        Ok(editor) => editor,
        Err(error) => return refused(error),
    };

    if !run.confirmed {
        let statements: Vec<Risky> = editor
            .session
            .statements(&run.sql)
            .iter()
            .zip(1..)
            .filter_map(|(statement, number)| {
                let reasons = statement.risks();

                (!reasons.is_empty()).then(|| Risky {
                    number,
                    sql: statement.text.chars().take(SHOWN_SQL).collect(),
                    reasons,
                })
            })
            .collect();

        if !statements.is_empty() {
            return Ok(Json(Reply::Confirm { statements }));
        }
    }

    let limits = Limits {
        rows: run.limit.unwrap_or(DEFAULT_ROWS),
        timeout: time_limit(run.timeout),
    };
    let runner = Arc::clone(&editor.session);
    let script = editor.session.redacted(&run.sql);
    let sql = run.sql;
    // Its own task: a request that is dropped, because the tab closed or the route timed out, must not leave the
    // script half run, with a cursor open and the transaction state unrecorded. Stopping it is a request of its own.
    let ran = tokio::spawn(async move { runner.run(&sql, limits).await }).await?;

    match ran {
        Ok(Some(report)) => {
            if !report.results.is_empty() {
                if let Some(actor) = Actor::of(&session, &connections) {
                    let succeeded = report.results.iter().all(|result| result.error.is_none());
                    let mut event = actor.did(input.request().ip(), "Ejecutar SQL", succeeded);

                    event.target.clone_from(&database);
                    event.detail = audit::statements(report.results.iter().map(|result| result.verb.as_str()));
                    audit::record(&config, event).await;
                }

                let entry = HistoryRun {
                    connection: connections::view(&session)
                        .map(|view| format!("{}@{}:{}", view.user, view.host, view.port))
                        .unwrap_or_default(),
                    database: &database,
                    script,
                    succeeded: report.results.iter().all(|result| result.error.is_none()),
                    duration_ms: report.results.iter().map(|result| result.duration_ms).sum(),
                };

                // The statements already ran: failing to note them down must not hide their results.
                if let Err(error) = QueryHistory::record(&connections.owner(&session)?, entry).await {
                    tracing::warn!(%error, "Could not record the SQL history");
                }
            }

            Ok(Json(Reply::Done {
                report,
                lost_transaction: editor.lost_transaction,
            }))
        }
        Ok(None) => Ok(Json(Reply::Busy)),
        Err(error) => refused(error),
    }
}

/// The `statement_timeout` for the seconds the editor asks for.
pub fn time_limit(seconds: Option<u64>) -> Option<Duration> {
    seconds.map(|seconds| Duration::from_secs(seconds.clamp(1, MAX_SECONDS)))
}

/// Why nothing ran, as a sentence for the editor to show where the results go.
pub fn reason(error: Error) -> laravel::Result<String> {
    Ok(match error {
        // The engine's own refusals are already sentences for the person.
        Error::Invalid(text) => text,
        Error::Db(_) => message(error)?,
        other => describe(&other),
    })
}

fn refused(error: Error) -> laravel::Result<Json<Reply>> {
    Ok(Json(Reply::Refused { error: reason(error)? }))
}
