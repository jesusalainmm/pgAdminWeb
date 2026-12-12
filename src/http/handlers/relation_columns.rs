use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::browse;
use pg_engine::design::columns::{self, ColumnChanges, Identity, NewColumn};
use pg_engine::design::resolve_type;
use pg_engine::structure;
use serde_json::{Value, json};

use super::relations::find_table;
use crate::connections::Connections;
use crate::http::postgres::{filled, refused};
use crate::http::toast;

/// The columns of a table or view, for choosing among them (the table a foreign key points at, say).
pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
) -> laravel::Result<Json<Vec<Value>>> {
    let client = connections.database_client(&session, &database).await?;

    super::relations::find(&client, &schema, &kind, &name).await?;

    let table = browse::describe(&client, &schema, &name)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    Ok(Json(
        table
            .columns
            .iter()
            .map(|column| json!({ "name": column.name, "dataType": column.data_type }))
            .collect(),
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct NewColumnForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    /// As it is written in SQL: `varchar(40)`, `numeric(10,2)`, `text[]`.
    #[validate(required, max_length(200), label = "tipo")]
    pub data_type: String,
    #[serde(default)]
    pub not_null: bool,
    #[validate(max_length(2000), label = "valor predeterminado")]
    pub default: Option<String>,
    /// `always` or `by_default`.
    #[validate(max_length(20), label = "identidad")]
    pub identity: Option<String>,
    /// The expression of a generated column.
    #[validate(max_length(2000), label = "expresión")]
    pub generated: Option<String>,
    #[validate(max_length(2000), label = "comentario")]
    pub comment: Option<String>,
}

pub(super) fn identity(text: &Option<String>) -> laravel::Result<Option<Identity>> {
    Ok(match filled(text).as_deref() {
        None => None,
        Some("always") => Some(Identity::Always),
        Some("by_default") => Some(Identity::ByDefault),
        Some(_) => return Err(laravel::abort(400)),
    })
}

/// Adds a column.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<NewColumnForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;

    let new = NewColumn {
        name: form.name.trim().to_owned(),
        data_type: form.data_type,
        not_null: form.not_null,
        default: filled(&form.default),
        identity: identity(&form.identity)?,
        generated: filled(&form.generated),
        comment: filled(&form.comment),
    };

    columns::add(&mut client, &schema, &name, &new)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Columna «{}» añadida.", new.name))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct ColumnForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    #[validate(required, max_length(200), label = "tipo")]
    pub data_type: String,
    /// How to turn the values it holds into the new type, if PostgreSQL can't by itself.
    #[validate(max_length(2000), label = "conversión")]
    pub using: Option<String>,
    #[serde(default)]
    pub not_null: bool,
    /// Blank drops the default.
    #[validate(max_length(2000), label = "valor predeterminado")]
    pub default: Option<String>,
    /// Blank removes the comment.
    #[validate(max_length(2000), label = "comentario")]
    pub comment: Option<String>,
}

/// Changes a column: whatever of its name, type, nullability, default and comment differs from what it is now, all
/// in one transaction.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name, column)): Params<(String, String, String, String, String)>,
    Valid(form): Valid<ColumnForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;

    let structure = structure::get(&client, &schema, &name)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let current = structure
        .columns
        .iter()
        .find(|candidate| candidate.name == column)
        .ok_or_else(|| laravel::abort(404))?;
    let new_name = form.name.trim().to_owned();
    let default = filled(&form.default);
    let comment = filled(&form.comment);
    // The type is compared as PostgreSQL spells it, so `varchar(40)` isn't a change to `character varying(40)`.
    let retyped = resolve_type(&client, &form.data_type)
        .await
        .map_err(|error| refused(error, "data_type"))?
        != current.data_type;
    let changes = ColumnChanges {
        name: (new_name != column).then(|| new_name.clone()),
        data_type: retyped.then(|| form.data_type.clone()),
        using: retyped.then(|| filled(&form.using)).flatten(),
        not_null: (form.not_null != current.not_null).then_some(form.not_null),
        default: (default != current.default).then_some(default),
        comment: (comment != current.comment).then_some(comment),
    };

    if changes == ColumnChanges::default() {
        invalid!(form => "No hay nada que cambiar.");
    }

    columns::alter(&mut client, &schema, &name, &column, &changes)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Columna «{new_name}» actualizada."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyColumnForm {
    /// The column's name, typed again: its values go with it.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    /// Drop what depends on it too, instead of refusing while anything does.
    #[serde(default)]
    pub cascade: bool,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name, column)): Params<(String, String, String, String, String)>,
    Valid(form): Valid<DestroyColumnForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != column {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;

    let structure = structure::get(&client, &schema, &name)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    laravel::abort_unless(structure.columns.iter().any(|candidate| candidate.name == column), 404)?;

    columns::remove(&mut client, &schema, &name, &column, form.cascade)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Columna «{column}» eliminada."))?;

    Ok(Redirect::back())
}
