//! The rows of a table or view as a file, or a dump of it alone.

use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::dump;
use pg_engine::export::{Source, export};
use serde_json::{Value, json};

use super::exports::{ExportForm, Wanted, dump_status, file_name, owner, parse, prepared, tool};
use super::relations::find;
use crate::config::pgweb::Pgweb;
use crate::connections::Connections;
use crate::transfers::Transfers;

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    config: Section<Pgweb>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
) -> laravel::Result<Page> {
    let active = connections.on_database(&session, &database).await?;
    let client = active.client(Some(&database)).await?;
    let relation = find(&client, &schema, &kind, &name).await?;
    let dump = dump_status(&config, &active).await?;

    Ok(inertia::render(
        "Export/Relation",
        props! {
            nav => json!({ "database": database, "schema": schema, "kind": kind, "object": name }),
            relation,
            dump,
        },
    ))
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    transfers: Inject<Transfers>,
    config: Section<Pgweb>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<ExportForm>,
) -> laravel::Result<Json<Value>> {
    let owner = owner(&session, &connections, &transfers)?;
    let active = connections.on_database(&session, &database).await?;

    find(&*active.client(Some(&database)).await?, &schema, &kind, &name).await?;

    let params = connections.active_params(&session).await?.with_database(&database);

    match parse(&form)? {
        Wanted::Dump(wanted) => {
            let extension = wanted.extension();
            let mut options = wanted.options()?;

            options.schema = None;
            options.table = Some((schema.clone(), name.clone()));

            let chunks = match tool(&config, &active).await {
                Ok((tool, major)) => dump::dump(&tool, &params, major, &options).await,
                Err(error) => Err(error),
            };

            prepared(&transfers, owner, file_name(&[&schema, &name], extension), chunks)
        }
        wanted => {
            // Sequences have no rows to speak of.
            laravel::abort_if(kind == "sequences", 404)?;

            let Some((format, extension)) = wanted.format() else {
                return Err(laravel::abort(422));
            };
            let file = file_name(&[&schema, &name], extension);
            let source = Source::Relation { schema, name };
            let chunks = export(&params, &source, &format).await;

            prepared(&transfers, owner, file, chunks)
        }
    }
}
