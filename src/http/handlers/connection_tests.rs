use std::time::Instant;

use laravel::config::Section;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;

use super::connections::{ProfileForm, account, owned};
use crate::config::pgweb::Pgweb;
use crate::connections;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResult {
    ok: bool,
    message: String,
    version: Option<String>,
    ssl: Option<bool>,
    elapsed_ms: u128,
}

/// Tries the form's values without saving them. An edited profile may leave its secrets blank to reuse the saved ones.
pub async fn store(
    session: Session,
    config: Section<Pgweb>,
    request: ValidRequest<ProfileForm>,
) -> laravel::Result<Json<TestResult>> {
    let started = Instant::now();
    let finish = |ok: bool, message: String, version: Option<String>, ssl: Option<bool>| {
        Json(TestResult {
            ok,
            message,
            version,
            ssl,
            elapsed_ms: started.elapsed().as_millis(),
        })
    };

    account(&session)?;

    let saved = match request.id {
        Some(id) => Some(owned(&session, id).await?),
        None => None,
    };

    if !config.profile_host_allowed(request.host.trim()) {
        return Ok(finish(false, "Este servidor no está permitido.".to_owned(), None, None));
    }

    let params = match request.spec(saved.as_ref()).params() {
        Ok(params) => params,
        Err(message) => return Ok(finish(false, message, None, None)),
    };

    Ok(match pg_engine::connect(&params).await {
        Ok(client) => {
            let info = client.info();

            finish(
                true,
                format!("Conexión correcta como {}.", info.session_user),
                Some(info.version_text.clone()),
                Some(info.ssl),
            )
        }
        Err(error) => finish(false, connections::describe(&error), None, None),
    })
}
