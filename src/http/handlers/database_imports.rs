//! Running a script file in a database, such as a plain dump.

use std::sync::Arc;

use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::import::{self, Progress};
use serde::Deserialize;
use serde_json::{Value, json};

use super::exports::invalid_form;
use super::imports::{ImportForm, open, started, upload};
use super::sql_runs::reason;
use crate::config::pgweb::Pgweb;
use crate::connections::Connections;
use crate::transfers::Transfers;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Script {
    /// All of it or nothing.
    single_transaction: bool,
    /// The statements that destroy data were shown to the person, who said yes.
    #[serde(default)]
    confirmed: bool,
}

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    config: Section<Pgweb>,
    Params(database): Params<String>,
) -> laravel::Result<Page> {
    connections.on_database(&session, &database).await?;

    Ok(inertia::render(
        "Import/Database",
        props! {
            nav => json!({ "database": database }),
            max_mb => config.import_limit_mb(),
        },
    ))
}

/// The file as text. Anything else is told apart, to say what to do with it.
fn text(mut bytes: Vec<u8>) -> laravel::Result<String> {
    if bytes.starts_with(b"PGDMP") {
        return Err(invalid_form(
            "Es un volcado en formato custom: restáuralo con pg_restore, o expórtalo como SQL.",
        ));
    }

    if bytes.starts_with(&[0x1f, 0x8b]) {
        return Err(invalid_form("El archivo está comprimido: descomprímelo antes."));
    }

    if bytes.starts_with(b"\xEF\xBB\xBF") {
        bytes.drain(..3);
    }

    String::from_utf8(bytes).map_err(|_| invalid_form("El archivo no está en UTF-8."))
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    transfers: Inject<Transfers>,
    config: Section<Pgweb>,
    Params(database): Params<String>,
    Valid(form): Valid<ImportForm>,
) -> laravel::Result<Json<Value>> {
    let wanted: Script = serde_json::from_str(&form.payload).map_err(|_| laravel::abort(422))?;
    let owner = connections.owner(&session)?;
    let script = text(upload(&config, &form.file).await?)?;
    let client = open(&connections, &session, &database).await?;
    let analyzed = match import::backslashes(&client).await {
        Ok(backslashes) => import::analyze(&script, backslashes),
        Err(error) => Err(error),
    };
    let analysis = match analyzed {
        Ok(analysis) => analysis,
        Err(error) => return Err(invalid_form(reason(error)?)),
    };

    if analysis.statements == 0 {
        return Err(invalid_form("El archivo no tiene ninguna sentencia."));
    }

    if wanted.single_transaction && analysis.transactional {
        return Err(invalid_form(
            "El archivo controla sus propias transacciones (BEGIN, COMMIT…): desactiva «Todo en una transacción».",
        ));
    }

    if analysis.risky > 0 && !wanted.confirmed {
        return Ok(Json(json!({ "status": "confirm", "analysis": analysis })));
    }

    let progress = Arc::new(Progress::new(script.len()));
    let canceller = client.canceller();
    let shared = Arc::clone(&progress);

    started(transfers.start(owner, progress, canceller, async move {
        import::script(&client, &script, wanted.single_transaction, &shared)
            .await
            .map(drop)
    }))
}
