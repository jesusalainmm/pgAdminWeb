//! The result of a query of the SQL editor as a file: all its rows, not only the ones shown.

use laravel::prelude::*;
use pg_engine::export::{Source, export};
use pg_engine::sql::split;
use serde::Deserialize;
use serde_json::Value;

use super::exports::{ExportForm, Wanted, file_name, owner, parse, prepared};
use crate::connections::{Connections, tab_id};
use crate::transfers::Transfers;

#[derive(Deserialize)]
struct Query {
    tab: String,
    /// The script that was run.
    script: String,
    /// Which of its statements, from 0: the place of its result.
    statement: usize,
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    transfers: Inject<Transfers>,
    Params(database): Params<String>,
    Valid(form): Valid<ExportForm>,
) -> laravel::Result<Json<Value>> {
    let query: Query = serde_json::from_str(&form.payload).map_err(|_| laravel::abort(422))?;
    let tab = tab_id(&query.tab)?;
    let wanted = parse(&form)?;

    // `INSERT` statements and dumps are of a table, not of a query.
    laravel::abort_unless(matches!(wanted, Wanted::Csv { .. } | Wanted::Json { .. }), 422)?;

    let Some((format, extension)) = wanted.format() else {
        return Err(laravel::abort(422));
    };
    let owner = owner(&session, &connections, &transfers)?;
    let active = connections.on_database(&session, &database).await?;
    let params = connections.active_params(&session).await?.with_database(&database);
    // What the tab has set, so that the same names and times come out. What it hasn't committed isn't seen.
    let editor = active.open_editor(tab, &database);
    // Split here, as the run was: the page only has the start of each statement.
    let statements = match &editor {
        Some(editor) => editor.statements(&query.script),
        None => split(&query.script, false),
    };
    let sql = statements
        .get(query.statement)
        .ok_or_else(|| laravel::abort(422))?
        .text
        .to_owned();
    let context = match &editor {
        Some(editor) => editor.export_context().await,
        None => None,
    };
    let source = Source::Query {
        sql,
        context: context.unwrap_or_default(),
    };
    let chunks = export(&params, &source, &format).await;

    prepared(
        &transfers,
        owner,
        file_name(&[&database, "consulta"], extension),
        chunks,
    )
}
