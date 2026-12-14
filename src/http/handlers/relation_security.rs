use laravel::prelude::*;
use pg_engine::objects::policies;

use super::relations::find_table;
use crate::connections::Connections;
use crate::http::postgres::refused;
use crate::http::toast;

#[laravel::input]
#[validate(anyone)]
pub struct SecurityForm {
    #[serde(default)]
    pub enabled: bool,
    /// The policies apply to the owner too.
    #[serde(default)]
    pub forced: bool,
}

/// Switches row-level security on a table.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<SecurityForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;

    policies::set_security(&mut client, &schema, &name, form.enabled, form.forced)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success("Seguridad de filas actualizada.")?;

    Ok(Redirect::back())
}
