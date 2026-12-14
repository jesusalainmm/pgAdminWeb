//! Imports: the server's page, which leads to a database, and how a running one goes. The other import handlers share
//! what is here.

use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::{Client, catalog};
use serde_json::{Value, json};

use super::exports::invalid_form;
use super::sql_runs::reason;
use crate::config::pgweb::Pgweb;
use crate::connections::Connections;
use crate::transfers::{Status, Transfers};

/// A file and, as one JSON text, what to do with it: as fields of their own, a tab as separator and an empty text for
/// `NULL` would be trimmed away.
#[laravel::input]
#[validate(anyone)]
pub struct ImportForm {
    #[validate(required, label = "archivo")]
    pub file: UploadedFile,
    #[validate(required, label = "importación")]
    pub payload: String,
}

/// The whole file, once it is known to be no larger than imports may be.
pub async fn upload(config: &Pgweb, file: &UploadedFile) -> laravel::Result<Vec<u8>> {
    let limit = config.import_limit_mb();

    if file.size() > limit * 1024 * 1024 {
        return Err(invalid_form(format!(
            "El archivo pasa de los {limit} MB que se pueden importar (PGWEB_MAX_IMPORT_MB)."
        )));
    }

    Ok(file.bytes().await?.to_vec())
}

/// A connection for the import alone, closed when it ends: a script may leave any setting changed.
pub async fn open(connections: &Connections, session: &Session, database: &str) -> laravel::Result<Client> {
    connections.on_database(session, database).await?;

    let params = connections.active_params(session).await?.with_database(database);

    match pg_engine::connect(&params).await {
        Ok(client) => Ok(client),
        Err(error) => Err(invalid_form(reason(error)?)),
    }
}

pub fn started(id: Result<String, &'static str>) -> laravel::Result<Json<Value>> {
    Ok(Json(json!({ "status": "started", "id": id.map_err(invalid_form)? })))
}

pub async fn index(session: Session, connections: Inject<Connections>) -> laravel::Result<Page> {
    let active = connections.current(&session).await?;
    let databases = catalog::databases(&*active.client(None).await?).await?;

    Ok(inertia::render("Import/Server", props! { databases }))
}

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    transfers: Inject<Transfers>,
    Params(id): Params<String>,
) -> laravel::Result<Json<Status>> {
    let status = transfers
        .status(&id, &connections.owner(&session)?)
        .ok_or_else(|| laravel::abort(404))?;

    Ok(Json(status))
}

/// Cancels a running import.
pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    transfers: Inject<Transfers>,
    Params(id): Params<String>,
) -> laravel::Result<Json<Value>> {
    let found = transfers.cancel(&id, &connections.owner(&session)?).await;

    laravel::abort_unless(found, 404)?;

    Ok(Json(json!({ "cancelled": true })))
}
