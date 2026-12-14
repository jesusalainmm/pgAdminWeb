use laravel::prelude::*;
use pg_engine::objects::views;

use super::relations::find;
use crate::connections::Connections;
use crate::http::postgres::refused;
use crate::http::toast;

#[laravel::input]
#[validate(anyone)]
pub struct ViewQueryForm {
    #[validate(required, label = "consulta")]
    pub query: String,
}

/// Gives a view another query. A materialized view can't be replaced, only dropped and made again.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<ViewQueryForm>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(kind == "views", 404)?;

    let mut client = connections.database_client(&session, &database).await?;

    find(&client, &schema, &kind, &name).await?;

    views::replace(&mut client, &schema, &name, &form.query)
        .await
        .map_err(|error| refused(error, "query"))?;

    toast::success("Vista actualizada.")?;

    Ok(Redirect::back())
}
