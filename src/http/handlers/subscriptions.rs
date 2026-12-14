use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::Secret;
use pg_engine::replication::{self, NewSubscription, Remote};
use serde::Deserialize;

use crate::connections::Connections;
use crate::http::postgres::refused;
use crate::http::toast;

/// The password is an exact text, so everything travels as one JSON field that the framework doesn't trim.
#[laravel::input]
#[validate(anyone)]
pub struct SubscriptionForm {
    #[validate(required, max_length(100000), label = "suscripción")]
    pub payload: String,
}

#[derive(Deserialize)]
struct SubscriptionInput {
    name: String,
    host: String,
    port: u16,
    dbname: String,
    user: String,
    #[serde(default)]
    password: String,
    ssl_mode: String,
    #[serde(default)]
    publications: Vec<String>,
    #[serde(default)]
    connect: bool,
    #[serde(default)]
    copy_data: bool,
    #[serde(default)]
    enabled: bool,
}

/// Subscribes to publications of another server. The connection is made by PostgreSQL, which is also what
/// decides whether this login may do it.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<SubscriptionForm>,
) -> laravel::Result<Redirect> {
    let input: SubscriptionInput = serde_json::from_str(&form.payload).map_err(|_| laravel::abort(400))?;
    let name = input.name.trim().to_owned();
    let host = input.host.trim().to_owned();
    let dbname = input.dbname.trim().to_owned();
    let user = input.user.trim().to_owned();

    if name.is_empty() || host.is_empty() || dbname.is_empty() || user.is_empty() {
        invalid!(form => "Completa el nombre, el servidor, la base de datos y el usuario.");
    }

    let new = NewSubscription {
        name: name.clone(),
        remote: Remote {
            host,
            port: input.port,
            dbname,
            user,
            password: Secret::new(input.password),
            ssl_mode: input.ssl_mode,
        },
        publications: input
            .publications
            .iter()
            .map(|publication| publication.trim().to_owned())
            .filter(|publication| !publication.is_empty())
            .collect(),
        connect: input.connect,
        copy_data: input.copy_data,
        enabled: input.enabled,
    };
    let client = connections.database_client(&session, &database).await?;

    replication::create_subscription(&client, &new)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Suscripción «{name}» creada."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct SubscriptionActionForm {
    /// `enable`, `disable` or `refresh`.
    #[validate(required, label = "acción")]
    pub action: String,
}

pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, subscription)): Params<(String, String)>,
    Valid(form): Valid<SubscriptionActionForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;
    let (done, result) = match form.action.as_str() {
        "enable" => (
            "activada",
            replication::set_enabled(&mut client, &subscription, true).await,
        ),
        "disable" => (
            "desactivada",
            replication::set_enabled(&mut client, &subscription, false).await,
        ),
        "refresh" => ("actualizada", replication::refresh(&client, &subscription).await),
        _ => return Err(laravel::abort(400)),
    };

    result.map_err(|error| refused(error, "action"))?;

    toast::success(&format!("Suscripción «{subscription}» {done}."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroySubscriptionForm {
    /// The subscription's name, typed again.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    /// Leave the replication slot on the other server, for when it can't be reached.
    #[serde(default)]
    pub keep_slot: bool,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, subscription)): Params<(String, String)>,
    Valid(form): Valid<DestroySubscriptionForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != subscription {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let mut client = connections.database_client(&session, &database).await?;

    replication::drop_subscription(&mut client, &subscription, form.keep_slot)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Suscripción «{subscription}» eliminada."))?;

    Ok(Redirect::back())
}
