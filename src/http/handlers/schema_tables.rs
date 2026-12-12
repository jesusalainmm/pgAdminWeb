use laravel::prelude::*;
use pg_engine::catalog;
use pg_engine::design::columns::NewColumn;
use pg_engine::design::tables::{self, NewTable};

use super::relation_columns::identity;
use crate::connections::{Connections, identifier};
use crate::http::postgres::{filled, refused};
use crate::http::{toast, urls};

/// One column of the table to create. Blank fields arrive as `null`, so none is required here: the engine says
/// what is missing.
#[laravel::input]
pub struct ColumnForm {
    pub name: Option<String>,
    /// As it is written in SQL: `varchar(40)`, `numeric(10,2)`, `text[]`.
    pub data_type: Option<String>,
    #[serde(default)]
    pub not_null: bool,
    pub default: Option<String>,
    /// `always` or `by_default`.
    pub identity: Option<String>,
    pub comment: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct NewTableForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    #[validate(max_length(2000), label = "comentario")]
    pub comment: Option<String>,
    #[serde(default)]
    pub columns: Vec<ColumnForm>,
    /// The columns of the primary key, in order.
    #[serde(default)]
    pub primary_key: Vec<String>,
}

/// Creates a table in the schema and opens its structure.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
    Valid(form): Valid<NewTableForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    laravel::abort_unless(catalog::schema_exists(&client, identifier(&schema)?).await?, 404)?;

    let columns = form
        .columns
        .into_iter()
        .map(|column| {
            Ok(NewColumn {
                name: filled(&column.name).unwrap_or_default(),
                data_type: filled(&column.data_type).unwrap_or_default(),
                not_null: column.not_null,
                default: filled(&column.default),
                identity: identity(&column.identity)?,
                generated: None,
                comment: filled(&column.comment),
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let new = NewTable {
        name: form.name.trim().to_owned(),
        columns,
        primary_key: form
            .primary_key
            .iter()
            .map(|column| column.trim().to_owned())
            .filter(|column| !column.is_empty())
            .collect(),
        comment: filled(&form.comment),
    };

    tables::create(&mut client, &schema, &new)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Tabla «{}» creada.", new.name))?;

    Ok(Redirect::to(urls::relation(&database, &schema, "tables", &new.name)))
}
