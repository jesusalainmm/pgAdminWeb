use laravel::prelude::*;
use pg_engine::catalog;
use pg_engine::design::columns::NewColumn;
use pg_engine::design::tables::{self, NewTable};
use pg_engine::objects::partitions::Strategy;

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
    /// `range`, `list` or `hash`, to make it a partitioned table.
    pub partition_strategy: Option<String>,
    #[serde(default)]
    pub partition_columns: Vec<String>,
}

fn trimmed(names: &[String]) -> Vec<String> {
    names
        .iter()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect()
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
    let partition_by = match filled(&form.partition_strategy).as_deref() {
        None => None,
        Some("range") => Some((Strategy::Range, trimmed(&form.partition_columns))),
        Some("list") => Some((Strategy::List, trimmed(&form.partition_columns))),
        Some("hash") => Some((Strategy::Hash, trimmed(&form.partition_columns))),
        Some(_) => return Err(laravel::abort(400)),
    };
    let new = NewTable {
        name: form.name.trim().to_owned(),
        columns,
        primary_key: trimmed(&form.primary_key),
        comment: filled(&form.comment),
        partition_by,
    };

    tables::create(&mut client, &schema, &new)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Tabla «{}» creada.", new.name))?;

    Ok(Redirect::to(urls::relation(&database, &schema, "tables", &new.name)))
}
