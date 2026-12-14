use laravel::http::{IntoResponse, Response};
use laravel::prelude::*;
use pg_engine::server::settings;

use crate::connections::Connections;
use crate::http::middleware;
use crate::http::postgres::refused;
use crate::http::toast;

/// `pg_reload_conf()`: the server reads its configuration files again.
pub async fn store(session: Session, connections: Inject<Connections>) -> laravel::Result<Response> {
    let client = connections.current(&session).await?.client(None).await?;
    let sent = settings::reload(&client)
        .await
        .map_err(|error| refused(error, "reload"))?;

    if sent {
        toast::success("Configuración recargada. Los parámetros que piden reinicio siguen pendientes.")?;

        Ok(Redirect::back().into_response())
    } else {
        toast::error("PostgreSQL no pudo recargar la configuración.")?;

        Ok(middleware::refused(Redirect::back()))
    }
}
