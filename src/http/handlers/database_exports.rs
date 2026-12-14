//! A full dump of a database, or of one of its schemas.

use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::{catalog, dump};
use serde_json::{Value, json};

use super::exports::{ExportForm, Wanted, dump_status, file_name, owner, parse, prepared, tool};
use crate::config::pgweb::Pgweb;
use crate::connections::{Connections, identifier};
use crate::transfers::Transfers;

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    config: Section<Pgweb>,
    Params(database): Params<String>,
) -> laravel::Result<Page> {
    let active = connections.on_database(&session, &database).await?;
    let client = active.client(Some(&database)).await?;
    let schemas: Vec<String> = catalog::schemas(&client)
        .await?
        .into_iter()
        .filter(|schema| !schema.system)
        .map(|schema| schema.name)
        .collect();
    let dump = dump_status(&config, &active).await?;

    Ok(inertia::render(
        "Export/Database",
        props! {
            nav => json!({ "database": database }),
            schemas,
            dump,
        },
    ))
}

// `pg_dump` sends its first chunk once it has read the catalog, which takes a while in a large database.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    transfers: Inject<Transfers>,
    config: Section<Pgweb>,
    Params(database): Params<String>,
    Valid(form): Valid<ExportForm>,
) -> laravel::Result<Json<Value>> {
    let Wanted::Dump(wanted) = parse(&form)? else {
        return Err(laravel::abort(422));
    };
    let owner = owner(&session, &connections, &transfers)?;
    let active = connections.on_database(&session, &database).await?;
    let params = connections.active_params(&session).await?.with_database(&database);
    let extension = wanted.extension();
    let options = wanted.options()?;

    if let Some(schema) = &options.schema {
        identifier(schema)?;
    }

    let name = match &options.schema {
        Some(schema) => file_name(&[&database, schema], extension),
        None => file_name(&[&database], extension),
    };
    let chunks = match tool(&config, &active).await {
        Ok((tool, major)) => dump::dump(&tool, &params, major, &options).await,
        Err(error) => Err(error),
    };

    prepared(&transfers, owner, name, chunks)
}
