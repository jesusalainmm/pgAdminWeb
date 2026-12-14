use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::objects::routines;
use serde_json::json;

use super::routines::find;
use crate::connections::Connections;

/// The SQL editor with a call to the routine, for the person to give it its arguments and run it.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, routine)): Params<(String, String)>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let routine = find(&client, &routine).await?;
    let initial = routines::call(&routine)?;

    Ok(inertia::render(
        "Sql/Editor",
        props! {
            nav => json!({ "database": database, "schema": routine.summary.schema }),
            initial => Some(initial),
        },
    ))
}
