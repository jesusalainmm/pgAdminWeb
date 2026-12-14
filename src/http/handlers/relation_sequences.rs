use laravel::prelude::*;
use pg_engine::objects::sequences;

use super::relations::find;
use super::schema_sequences::{SequenceFields, number};
use crate::connections::Connections;
use crate::http::postgres::refused;
use crate::http::toast;

#[laravel::input]
#[validate(anyone)]
pub struct ChangeSequenceForm {
    pub settings: SequenceFields,
    /// The value the next `nextval` returns. Blank leaves the count where it is.
    pub restart: Option<String>,
}

/// Changes what a sequence counts with, and where it is.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<ChangeSequenceForm>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(kind == "sequences", 404)?;

    let mut client = connections.database_client(&session, &database).await?;

    find(&client, &schema, &kind, &name).await?;

    let settings = form.settings.settings()?;
    let restart = number("restart", &form.restart)?;

    sequences::alter(&mut client, &schema, &name, &settings, restart)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success("Secuencia actualizada.")?;

    Ok(Redirect::back())
}
