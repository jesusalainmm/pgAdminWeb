//! The export page of a schema. The dump itself is one of the database that keeps to the schema.

use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use super::exports::dump_status;
use crate::config::pgweb::Pgweb;
use crate::connections::{Connections, identifier};

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    config: Section<Pgweb>,
    Params((database, schema)): Params<(String, String)>,
) -> laravel::Result<Page> {
    identifier(&schema)?;

    let active = connections.on_database(&session, &database).await?;
    let client = active.client(Some(&database)).await?;
    let exists = client
        .query_opt(
            "SELECT 1 FROM pg_catalog.pg_namespace WHERE nspname = $1::text",
            &[&schema],
        )
        .await
        .map_err(pg_engine::Error::from)?;

    laravel::abort_if(exists.is_none(), 404)?;

    let dump = dump_status(&config, &active).await?;

    Ok(inertia::render(
        "Export/Schema",
        props! {
            nav => json!({ "database": database, "schema": schema }),
            dump,
        },
    ))
}
