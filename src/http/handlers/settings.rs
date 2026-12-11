use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::server::settings;

use crate::connections::{Connections, identifier};
use crate::http::postgres::refused;
use crate::http::toast;

pub async fn index(session: Session, connections: Inject<Connections>) -> laravel::Result<Page> {
    let client = connections.current(&session).await?.client(None).await?;

    Ok(inertia::render(
        "Settings/Index",
        props! { settings => settings::list(&client).await? },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct SettingForm {
    /// Blank is a valid value for some parameters, such as an empty list of libraries.
    #[serde(default)]
    #[validate(max_length(4000), label = "valor")]
    pub value: String,
}

/// What the person has to do next for a change in `postgresql.auto.conf` to take effect.
fn next_step(context: &str) -> &'static str {
    if context == "postmaster" {
        "Hay que reiniciar el servidor para aplicarlo."
    } else {
        "Recarga la configuración para aplicarlo."
    }
}

/// `ALTER SYSTEM SET`.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params(name): Params<String>,
    Valid(form): Valid<SettingForm>,
) -> laravel::Result<Redirect> {
    identifier(&name)?;

    let client = connections.current(&session).await?.client(None).await?;
    let context = settings::set_system(&client, &name, &form.value)
        .await
        .map_err(|error| refused(error, "value"))?;

    toast::success(&format!(
        "«{name}» guardado en postgresql.auto.conf. {}",
        next_step(&context)
    ))?;

    Ok(Redirect::back())
}

/// `ALTER SYSTEM RESET`: back to the value the configuration files give.
pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params(name): Params<String>,
) -> laravel::Result<Redirect> {
    identifier(&name)?;

    let client = connections.current(&session).await?.client(None).await?;
    let context = settings::reset_system(&client, &name)
        .await
        .map_err(|error| refused(error, "value"))?;

    toast::success(&format!(
        "«{name}» quitado de postgresql.auto.conf. {}",
        next_step(&context)
    ))?;

    Ok(Redirect::back())
}
