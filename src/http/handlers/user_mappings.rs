use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::foreign;

use super::foreign_servers::options;
use crate::connections::Connections;
use crate::http::postgres::refused;
use crate::http::toast;

#[laravel::input]
#[validate(anyone)]
pub struct NewMappingForm {
    /// A role, or `public` for every role without a mapping of its own.
    #[validate(required, max_length(63), label = "rol")]
    pub user: String,
    /// A JSON array of `{name, value}`.
    #[validate(max_length(100000), label = "opciones")]
    pub payload: Option<String>,
}

/// Says as whom a role connects to a foreign server.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, server)): Params<(String, String)>,
    Valid(form): Valid<NewMappingForm>,
) -> laravel::Result<Redirect> {
    let options = options(&form.payload)?;
    let mut client = connections.database_client(&session, &database).await?;

    foreign::create_mapping(&mut client, &server, Some(&form.user), &options)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success("Mapeo de usuario creado.")?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyMappingForm {
    #[validate(required, label = "rol")]
    pub user: String,
    /// The role's name, typed again.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, server)): Params<(String, String)>,
    Valid(form): Valid<DestroyMappingForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != form.user {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let mut client = connections.database_client(&session, &database).await?;

    foreign::drop_mapping(&mut client, &server, Some(&form.user))
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success("Mapeo de usuario eliminado.")?;

    Ok(Redirect::back())
}
