use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::ActiveConnection;

use super::connections::owned;
use crate::connections::{self, ConnectionView, Connections, Target};

#[laravel::input]
#[validate(anyone)]
pub struct Activation {
    #[validate(required, label = "conexión")]
    connection: String,
    /// For a profile that doesn't keep its password.
    password: Option<String>,
}

/// Switches the session to another connection. The previous one closes only after the new one opened.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Valid(form): Valid<Activation>,
) -> laravel::Result<Redirect> {
    let Some(target) = Target::parse(&form.connection) else {
        invalid!(connection => "La conexión no es válida.");
    };

    let (name, profile, params, secret) = match target {
        Target::Principal => (
            "Principal".to_owned(),
            None,
            connections.principal(&session)?.params(),
            None,
        ),
        Target::Profile(id) => {
            let profile = owned(&session, id).await?;
            let params = match profile.params(form.password.as_deref()) {
                Ok(params) => params,
                Err(message) => invalid!(password => message),
            };
            let secret = profile.password.is_none().then(|| form.password.clone()).flatten();

            (profile.name.clone(), Some(profile), params, secret)
        }
    };

    let active = match ActiveConnection::open(params.clone()).await {
        Ok(active) => active,
        Err(error) => invalid!(connection => connections::describe(&error)),
    };
    let view = ConnectionView::new(&name, profile.as_ref(), &params, active.info());
    let version = active.info().version_text.clone();

    connections.switch(&session, target, active, &view, secret.as_deref())?;

    if let Some(mut profile) = profile {
        update!(profile {
            last_version: Some(version),
            last_connected_at: Some(laravel::now())
        })
        .await?;
    }

    crate::http::toast::success(&format!("Conexión activa: {name}."))?;

    Ok(redirect!(super::home::show))
}
