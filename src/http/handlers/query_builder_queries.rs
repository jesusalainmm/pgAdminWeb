//! The script for what the query builder's form holds. Nothing runs here.

use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::Error;
use pg_engine::builder::{self, Selection};
use pg_engine::diagram::diagram;
use serde::Deserialize;
use serde_json::{Value, json};

use super::sql_runs::RunForm;
use crate::connections::Connections;

#[derive(Deserialize)]
struct Request {
    /// The schema the page was narrowed to, so both see the same tables.
    schema: Option<String>,
    selection: Selection,
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<RunForm>,
) -> laravel::Result<Json<Value>> {
    let client = connections.database_client(&session, &database).await?;
    // One JSON text: `TrimStrings` would take the spaces off the values of the filters.
    let request: Request = serde_json::from_str(&form.payload).map_err(|_| laravel::abort(422))?;
    let catalog = diagram(&client, request.schema.as_deref().filter(|schema| !schema.is_empty())).await?;

    match builder::build(&catalog, &request.selection) {
        Ok(sql) => Ok(Json(json!({ "sql": sql }))),
        Err(Error::Invalid(message)) => invalid!(payload => format!("No se pudo generar la consulta: {message}.")),
        Err(error) => Err(error.into()),
    }
}
