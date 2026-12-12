use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::design::indexes::{self, Key, NewIndex, Nulls};
use pg_engine::structure;

use super::relations::find_table;
use crate::connections::Connections;
use crate::http::postgres::{filled, refused};
use crate::http::toast;

#[laravel::input]
pub struct KeyForm {
    /// A column of the table…
    pub column: Option<String>,
    /// …or an expression over them.
    pub expression: Option<String>,
    #[serde(default)]
    pub descending: bool,
    /// `first` or `last`; left out, PostgreSQL's own order.
    pub nulls: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct NewIndexForm {
    #[validate(max_length(63), label = "nombre")]
    pub name: Option<String>,
    #[validate(required, max_length(63), label = "método")]
    pub method: String,
    #[serde(default)]
    pub unique: bool,
    #[serde(default)]
    pub keys: Vec<KeyForm>,
    #[serde(default)]
    pub include: Vec<String>,
    #[validate(max_length(2000), label = "condición")]
    pub predicate: Option<String>,
    #[serde(default)]
    pub concurrently: bool,
}

fn nulls(text: &Option<String>) -> laravel::Result<Nulls> {
    Ok(match filled(text).as_deref() {
        None => Nulls::Default,
        Some("first") => Nulls::First,
        Some("last") => Nulls::Last,
        Some(_) => return Err(laravel::abort(400)),
    })
}

/// Creates an index. Built `CONCURRENTLY` it takes as long as it takes, so the request gets ten minutes.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<NewIndexForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;

    let new = NewIndex {
        name: filled(&form.name),
        method: form.method.trim().to_owned(),
        unique: form.unique,
        keys: form
            .keys
            .into_iter()
            .map(|key| {
                Ok(Key {
                    column: filled(&key.column),
                    expression: filled(&key.expression),
                    descending: key.descending,
                    nulls: nulls(&key.nulls)?,
                })
            })
            .collect::<laravel::Result<_>>()?,
        include: form
            .include
            .iter()
            .map(|column| column.trim().to_owned())
            .filter(|column| !column.is_empty())
            .collect(),
        predicate: filled(&form.predicate),
        concurrently: form.concurrently,
    };

    indexes::create(&mut client, &schema, &name, &new)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success("Índice creado.")?;

    Ok(Redirect::back())
}

/// The table's index of that name: another table's is a 404 even if it exists.
async fn owned(client: &pg_engine::Client, schema: &str, table: &str, index: &str) -> laravel::Result<()> {
    let structure = structure::get(client, schema, table)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    laravel::abort_unless(structure.indexes.iter().any(|candidate| candidate.name == index), 404)
}

#[laravel::input]
#[validate(anyone)]
pub struct RenameIndexForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
}

pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name, index)): Params<(String, String, String, String, String)>,
    Valid(form): Valid<RenameIndexForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;
    owned(&client, &schema, &name, &index).await?;

    let new_name = form.name.trim().to_owned();

    if new_name == index {
        invalid!(name => "Es el nombre que ya tiene.");
    }

    indexes::rename(&mut client, &schema, &index, &new_name)
        .await
        .map_err(|error| refused(error, "name"))?;

    toast::success(&format!("Índice «{new_name}» renombrado."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyIndexForm {
    /// The index's name, typed again.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    /// Without blocking writes to the table. Can't be combined with `cascade`.
    #[serde(default)]
    pub concurrently: bool,
    #[serde(default)]
    pub cascade: bool,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name, index)): Params<(String, String, String, String, String)>,
    Valid(form): Valid<DestroyIndexForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != index {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;
    owned(&client, &schema, &name, &index).await?;

    indexes::remove(&mut client, &schema, &index, form.concurrently, form.cascade)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Índice «{index}» eliminado."))?;

    Ok(Redirect::back())
}
