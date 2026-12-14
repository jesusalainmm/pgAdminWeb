use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::Client;
use pg_engine::objects::triggers::{self, NewTrigger, Timing};
use pg_engine::structure::{self, TriggerState};

use super::relations::find;
use crate::connections::Connections;
use crate::http::postgres::{filled, refused};
use crate::http::toast;

/// Triggers hang from tables, views and foreign tables; the other relations have none.
async fn relation(client: &Client, schema: &str, kind: &str, name: &str) -> laravel::Result<()> {
    laravel::abort_unless(matches!(kind, "tables" | "views" | "foreign-tables"), 404)?;
    find(client, schema, kind, name).await?;

    Ok(())
}

/// The relation's trigger of that name: another relation's is a 404 even if it exists.
async fn owned(client: &Client, schema: &str, table: &str, trigger: &str) -> laravel::Result<()> {
    let structure = structure::get(client, schema, table)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    laravel::abort_unless(
        structure.triggers.iter().any(|candidate| candidate.name == trigger),
        404,
    )
}

#[laravel::input]
#[validate(anyone)]
pub struct NewTriggerForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    /// `before`, `after` or `instead_of`.
    #[validate(required, max_length(20), label = "momento")]
    pub timing: String,
    #[serde(default)]
    pub insert: bool,
    #[serde(default)]
    pub update: bool,
    #[serde(default)]
    pub delete: bool,
    #[serde(default)]
    pub truncate: bool,
    #[serde(default)]
    pub update_columns: Vec<String>,
    #[serde(default)]
    pub for_each_row: bool,
    #[validate(required, max_length(63), label = "esquema de la función")]
    pub function_schema: String,
    #[validate(required, max_length(63), label = "función")]
    pub function_name: String,
    /// The texts the function reads in `TG_ARGV`, as one JSON array: a blank one is a value like any other.
    pub arguments: Option<String>,
    #[validate(max_length(2000), label = "condición")]
    pub when: Option<String>,
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<NewTriggerForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    relation(&client, &schema, &kind, &name).await?;

    let trigger = NewTrigger {
        name: form.name.trim().to_owned(),
        timing: Some(match form.timing.as_str() {
            "before" => Timing::Before,
            "after" => Timing::After,
            "instead_of" => Timing::InsteadOf,
            _ => return Err(laravel::abort(400)),
        }),
        insert: form.insert,
        update: form.update,
        delete: form.delete,
        truncate: form.truncate,
        update_columns: form.update_columns,
        for_each_row: form.for_each_row,
        function_schema: form.function_schema,
        function_name: form.function_name,
        arguments: match filled(&form.arguments) {
            Some(text) => serde_json::from_str(&text).map_err(|_| laravel::abort(400))?,
            None => Vec::new(),
        },
        when: filled(&form.when),
    };

    triggers::create(&mut client, &schema, &name, &trigger)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Disparador «{}» creado.", trigger.name))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct TriggerStateForm {
    /// `enabled`, `disabled`, `replica` or `always`.
    #[validate(required, label = "estado")]
    pub state: String,
}

pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name, trigger)): Params<(String, String, String, String, String)>,
    Valid(form): Valid<TriggerStateForm>,
) -> laravel::Result<Redirect> {
    let state = match form.state.as_str() {
        "enabled" => TriggerState::Enabled,
        "disabled" => TriggerState::Disabled,
        "replica" => TriggerState::Replica,
        "always" => TriggerState::Always,
        _ => return Err(laravel::abort(400)),
    };
    let mut client = connections.database_client(&session, &database).await?;

    relation(&client, &schema, &kind, &name).await?;
    owned(&client, &schema, &name, &trigger).await?;

    triggers::set_state(&mut client, &schema, &name, &trigger, state)
        .await
        .map_err(|error| refused(error, "state"))?;

    toast::success(&format!("Disparador «{trigger}» actualizado."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyTriggerForm {
    /// The trigger's name, typed again.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    #[serde(default)]
    pub cascade: bool,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name, trigger)): Params<(String, String, String, String, String)>,
    Valid(form): Valid<DestroyTriggerForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != trigger {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let mut client = connections.database_client(&session, &database).await?;

    relation(&client, &schema, &kind, &name).await?;
    owned(&client, &schema, &name, &trigger).await?;

    triggers::remove(&mut client, &schema, &name, &trigger, form.cascade)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Disparador «{trigger}» eliminado."))?;

    Ok(Redirect::back())
}
