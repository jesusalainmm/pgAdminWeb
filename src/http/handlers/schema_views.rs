use laravel::prelude::*;
use pg_engine::catalog;
use pg_engine::objects::views::{self, NewView};

use crate::connections::{Connections, identifier};
use crate::http::postgres::refused;
use crate::http::{toast, urls};

#[laravel::input]
#[validate(anyone)]
pub struct NewViewForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    /// The `SELECT` it stands for.
    #[validate(required, label = "consulta")]
    pub query: String,
    #[serde(default)]
    pub materialized: bool,
    #[serde(default)]
    pub with_data: bool,
}

/// Creates a view or a materialized view and opens it.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
    Valid(form): Valid<NewViewForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    laravel::abort_unless(catalog::schema_exists(&client, identifier(&schema)?).await?, 404)?;

    let new = NewView {
        name: form.name.trim().to_owned(),
        query: form.query,
        materialized: form.materialized,
        with_data: form.with_data,
    };

    views::create(&mut client, &schema, &new)
        .await
        .map_err(|error| refused(error, "query"))?;

    let kind = if new.materialized {
        "materialized-views"
    } else {
        "views"
    };

    toast::success(&format!("Vista «{}» creada.", new.name))?;

    Ok(Redirect::to(urls::relation(&database, &schema, kind, &new.name)))
}
