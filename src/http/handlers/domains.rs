use laravel::prelude::*;
use pg_engine::objects::types;

use super::routines::oid;
use crate::connections::Connections;
use crate::http::postgres::{filled, refused};
use crate::http::toast;

#[laravel::input]
#[validate(anyone)]
pub struct DomainForm {
    /// Blank removes the default.
    #[validate(max_length(2000), label = "valor predeterminado")]
    pub default: Option<String>,
    #[serde(default)]
    pub not_null: bool,
}

/// The default and `NOT NULL` of a domain.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, data_type)): Params<(String, String)>,
    Valid(form): Valid<DomainForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    types::alter_domain(
        &mut client,
        oid(&data_type)?,
        filled(&form.default).as_deref(),
        form.not_null,
    )
    .await
    .map_err(|error| refused(error, "form"))?;

    toast::success("Dominio actualizado.")?;

    Ok(Redirect::back())
}
