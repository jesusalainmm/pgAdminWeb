//! Loading a CSV file into a table.

use std::sync::Arc;

use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::browse;
use pg_engine::import::{self, CsvImport, Encoding, Progress};
use serde::Deserialize;
use serde_json::{Value, json};

use super::exports::invalid_form;
use super::imports::{ImportForm, open, started, upload};
use super::relations::find_table;
use crate::config::pgweb::Pgweb;
use crate::connections::Connections;
use crate::transfers::Transfers;

#[derive(Deserialize)]
struct Csv {
    /// For each field of the file, the column it fills.
    columns: Vec<Option<String>>,
    header: bool,
    delimiter: char,
    null: String,
    encoding: String,
    truncate: bool,
    /// The table's name, typed to empty it first.
    #[serde(default)]
    confirm: String,
}

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    config: Section<Pgweb>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let relation = find_table(&client, &schema, &kind, &name).await?;
    let table = browse::describe(&client, &schema, &name)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    Ok(inertia::render(
        "Import/Relation",
        props! {
            nav => json!({ "database": database, "schema": schema, "kind": kind, "object": name }),
            relation,
            columns => table.columns,
            max_mb => config.import_limit_mb(),
        },
    ))
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    transfers: Inject<Transfers>,
    config: Section<Pgweb>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<ImportForm>,
) -> laravel::Result<Json<Value>> {
    let wanted: Csv = serde_json::from_str(&form.payload).map_err(|_| laravel::abort(422))?;
    let encoding = match wanted.encoding.as_str() {
        "utf8" => Encoding::Utf8,
        "latin1" => Encoding::Latin1,
        "win1252" => Encoding::Windows1252,
        _ => return Err(laravel::abort(422)),
    };

    if wanted.truncate && wanted.confirm != name {
        return Err(invalid_form(format!(
            "Para vaciar la tabla antes, escribe su nombre: {name}."
        )));
    }

    let owner = connections.owner(&session)?;
    let data = upload(&config, &form.file).await?;
    let client = open(&connections, &session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;

    let import = CsvImport {
        schema,
        table: name,
        columns: wanted.columns,
        header: wanted.header,
        delimiter: wanted.delimiter,
        null: wanted.null,
        encoding,
        truncate: wanted.truncate,
    };
    let progress = Arc::new(Progress::new(data.len()));
    let canceller = client.canceller();
    let shared = Arc::clone(&progress);

    started(transfers.start(owner, progress, canceller, async move {
        import::csv(&client, &import, &data, &shared).await.map(drop)
    }))
}
