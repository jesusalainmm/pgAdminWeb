use laravel::prelude::*;
use pg_engine::catalog::MAX_PAGE;
use pg_engine::ddl::{self, Script};
use pg_engine::relations;
use serde_json::{Value, json};

use crate::connections::{Connections, identifier};
use crate::http::postgres::filled;

/// The most objects one request writes the script of, since each costs a few catalog queries.
const MAX_OBJECTS: usize = 200;

#[laravel::query]
pub struct Selection {
    /// A JSON array of names. Without it, the whole schema.
    names: Option<String>,
}

/// The statements that recreate some tables, views and sequences of the schema, or all of them. The sequences
/// that chosen tables own are included.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
    Query(selection): Query<Selection>,
) -> laravel::Result<Json<Value>> {
    identifier(&schema)?;

    let client = connections.database_client(&session, &database).await?;
    let (names, truncated): (Vec<String>, bool) = match filled(&selection.names) {
        Some(text) => {
            let names: Vec<String> = serde_json::from_str(&text).map_err(|_| laravel::abort(400))?;

            laravel::abort_if(names.len() > MAX_OBJECTS, 400)?;

            // A table's script calls `nextval` on the sequences its columns own, so they come along.
            let mut names = names;
            let owned = relations::owned_sequences(&client, &schema, &names).await?;

            let missing: Vec<String> = owned.into_iter().filter(|owned| !names.contains(owned)).collect();

            names.extend(missing);

            (names, false)
        }
        None => {
            let page = relations::list(&client, &schema, None, None, 0, MAX_PAGE).await?;
            let truncated = page.total > MAX_OBJECTS as i64;

            (
                page.items
                    .into_iter()
                    .take(MAX_OBJECTS)
                    .map(|entry| entry.name)
                    .collect(),
                truncated,
            )
        }
    };
    let mut scripts = Vec::with_capacity(names.len());

    for name in &names {
        if let Some(script) = ddl::relation(&client, &schema, name).await? {
            scripts.push(script);
        }
    }

    Ok(Json(json!({
        "sql": Script::combine(&scripts),
        "count": scripts.len(),
        // The schema has more objects than the script covers.
        "truncated": truncated,
    })))
}
