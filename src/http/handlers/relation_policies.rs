use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::Client;
use pg_engine::objects::policies::{self, Command, Rules};

use super::relations::find_table;
use crate::connections::Connections;
use crate::http::postgres::{filled, refused};
use crate::http::toast;

/// The table's policy of that name: another table's is a 404 even if it exists.
async fn owned(client: &Client, schema: &str, table: &str, policy: &str) -> laravel::Result<()> {
    let security = policies::get(client, schema, table)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    laravel::abort_unless(security.policies.iter().any(|candidate| candidate.name == policy), 404)
}

#[laravel::input]
#[validate(anyone)]
pub struct NewPolicyForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    #[serde(default)]
    pub permissive: bool,
    /// `all`, `select`, `insert`, `update` or `delete`.
    #[validate(required, label = "operación")]
    pub command: String,
    /// None at all stands for every role.
    #[serde(default)]
    pub roles: Vec<String>,
    #[validate(max_length(2000), label = "condición de lectura")]
    pub using: Option<String>,
    #[validate(max_length(2000), label = "condición de escritura")]
    pub check: Option<String>,
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<NewPolicyForm>,
) -> laravel::Result<Redirect> {
    let command = match form.command.as_str() {
        "all" => Command::All,
        "select" => Command::Select,
        "insert" => Command::Insert,
        "update" => Command::Update,
        "delete" => Command::Delete,
        _ => return Err(laravel::abort(400)),
    };
    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;

    let policy = form.name.trim();
    let rules = Rules {
        roles: form.roles,
        using: filled(&form.using),
        check: filled(&form.check),
    };

    policies::create(&mut client, &schema, &name, policy, form.permissive, command, &rules)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Política «{policy}» creada."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct PolicyForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    #[serde(default)]
    pub roles: Vec<String>,
    /// Left blank, the condition stays as it is.
    #[validate(max_length(2000), label = "condición de lectura")]
    pub using: Option<String>,
    #[validate(max_length(2000), label = "condición de escritura")]
    pub check: Option<String>,
}

pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name, policy)): Params<(String, String, String, String, String)>,
    Valid(form): Valid<PolicyForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;
    owned(&client, &schema, &name, &policy).await?;

    let new_name = form.name.trim();
    let rules = Rules {
        roles: form.roles,
        using: filled(&form.using),
        check: filled(&form.check),
    };

    policies::alter(&mut client, &schema, &name, &policy, new_name, &rules)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Política «{new_name}» actualizada."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyPolicyForm {
    /// The policy's name, typed again.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name, policy)): Params<(String, String, String, String, String)>,
    Valid(form): Valid<DestroyPolicyForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != policy {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;
    owned(&client, &schema, &name, &policy).await?;

    policies::remove(&mut client, &schema, &name, &policy)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Política «{policy}» eliminada."))?;

    Ok(Redirect::back())
}
