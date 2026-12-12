use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::design::constraints::{self, Action, Definition, NewConstraint};
use pg_engine::structure;

use super::relations::find_table;
use crate::connections::Connections;
use crate::http::postgres::{filled, refused};
use crate::http::toast;

#[laravel::input]
#[validate(anyone)]
pub struct NewConstraintForm {
    #[validate(max_length(63), label = "nombre")]
    pub name: Option<String>,
    /// `primary-key`, `unique`, `check` or `foreign`.
    #[validate(required, max_length(20), label = "tipo")]
    pub kind: String,
    /// The columns of the table the constraint covers.
    #[serde(default)]
    pub columns: Vec<String>,
    #[serde(default)]
    pub nulls_not_distinct: bool,
    /// The condition of a check.
    #[validate(max_length(2000), label = "condición")]
    pub expression: Option<String>,
    #[validate(max_length(63), label = "esquema")]
    pub reference_schema: Option<String>,
    #[validate(max_length(63), label = "tabla")]
    pub reference_table: Option<String>,
    #[serde(default)]
    pub referenced: Vec<String>,
    /// `no_action`, `restrict`, `cascade`, `set_null` or `set_default`.
    pub on_delete: Option<String>,
    pub on_update: Option<String>,
    #[serde(default)]
    pub deferrable: bool,
    #[serde(default)]
    pub initially_deferred: bool,
    #[serde(default)]
    pub match_full: bool,
    #[serde(default)]
    pub not_valid: bool,
}

fn action(text: &Option<String>) -> laravel::Result<Action> {
    Ok(match filled(text).as_deref() {
        None | Some("no_action") => Action::NoAction,
        Some("restrict") => Action::Restrict,
        Some("cascade") => Action::Cascade,
        Some("set_null") => Action::SetNull,
        Some("set_default") => Action::SetDefault,
        Some(_) => return Err(laravel::abort(400)),
    })
}

fn clean(values: &[String]) -> Vec<String> {
    values
        .iter()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .collect()
}

/// Adds a constraint. PostgreSQL checks the rows the table has, which can take a while.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<NewConstraintForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;

    let columns = clean(&form.columns);
    let definition = match form.kind.as_str() {
        "primary-key" => Definition::PrimaryKey { columns },
        "unique" => Definition::Unique {
            columns,
            nulls_not_distinct: form.nulls_not_distinct,
        },
        "check" => {
            let Some(expression) = filled(&form.expression) else {
                invalid!(expression => "Escribe la condición que deben cumplir las filas.");
            };

            Definition::Check { expression }
        }
        "foreign" => {
            let (Some(target_schema), Some(target)) = (filled(&form.reference_schema), filled(&form.reference_table))
            else {
                invalid!(reference_table => "Elige la tabla a la que apunta.");
            };

            Definition::Foreign {
                columns,
                schema: target_schema,
                table: target,
                referenced: clean(&form.referenced),
                on_delete: action(&form.on_delete)?,
                on_update: action(&form.on_update)?,
                deferrable: form.deferrable,
                initially_deferred: form.initially_deferred,
                full: form.match_full,
            }
        }
        _ => return Err(laravel::abort(400)),
    };

    constraints::add(
        &mut client,
        &schema,
        &name,
        &NewConstraint {
            name: filled(&form.name),
            definition,
            not_valid: form.not_valid,
        },
    )
    .await
    .map_err(|error| refused(error, "form"))?;

    toast::success("Restricción añadida.")?;

    Ok(Redirect::back())
}

/// The table's constraint of that name: another table's is a 404 even if it exists.
pub(super) async fn owned(client: &pg_engine::Client, schema: &str, table: &str, name: &str) -> laravel::Result<()> {
    let structure = structure::get(client, schema, table)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    laravel::abort_unless(
        structure.constraints.iter().any(|candidate| candidate.name == name),
        404,
    )
}

#[laravel::input]
#[validate(anyone)]
pub struct RenameConstraintForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
}

pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name, constraint)): Params<(String, String, String, String, String)>,
    Valid(form): Valid<RenameConstraintForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;
    owned(&client, &schema, &name, &constraint).await?;

    let new_name = form.name.trim().to_owned();

    if new_name == constraint {
        invalid!(name => "Es el nombre que ya tiene.");
    }

    constraints::rename(&mut client, &schema, &name, &constraint, &new_name)
        .await
        .map_err(|error| refused(error, "name"))?;

    toast::success(&format!("Restricción «{new_name}» renombrada."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyConstraintForm {
    /// The constraint's name, typed again.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    /// Drop what depends on it too (foreign keys that need a key), instead of refusing while anything does.
    #[serde(default)]
    pub cascade: bool,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name, constraint)): Params<(String, String, String, String, String)>,
    Valid(form): Valid<DestroyConstraintForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != constraint {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;
    owned(&client, &schema, &name, &constraint).await?;

    constraints::remove(&mut client, &schema, &name, &constraint, form.cascade)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Restricción «{constraint}» eliminada."))?;

    Ok(Redirect::back())
}
