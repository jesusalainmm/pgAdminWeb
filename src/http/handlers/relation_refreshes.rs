use laravel::prelude::*;
use pg_engine::objects::views;

use super::relations::find;
use crate::connections::Connections;
use crate::http::postgres::refused;
use crate::http::toast;

#[laravel::input]
#[validate(anyone)]
pub struct RefreshForm {
    /// Keeps the view readable meanwhile, which needs a unique index.
    #[serde(default)]
    pub concurrently: bool,
    /// Without it the view is left empty.
    #[serde(default)]
    pub with_data: bool,
}

/// Runs the query of a materialized view again.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<RefreshForm>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(kind == "materialized-views", 404)?;

    let mut client = connections.database_client(&session, &database).await?;

    find(&client, &schema, &kind, &name).await?;

    views::refresh(&mut client, &schema, &name, form.concurrently, form.with_data)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(if form.with_data {
        "Vista materializada actualizada."
    } else {
        "Vista materializada vaciada."
    })?;

    Ok(Redirect::back())
}
