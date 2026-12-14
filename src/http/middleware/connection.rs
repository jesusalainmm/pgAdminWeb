use laravel::http::{Next, Request, Response, middleware};
use laravel::inertia;
use laravel::prelude::*;
use pg_engine::Error as PgError;

use crate::connections::{self, Connections};
use crate::http::handlers::sessions;
use crate::http::toast;

/// For routes that need a server: sends guests to the login and brings the connection back after a restart.
#[middleware]
pub async fn ensure_connected(
    session: Session,
    connections: Inject<Connections>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if !connections::is_signed_in(&session) {
        return Ok(redirect!(sessions::create).into_response());
    }

    if let Err(error) = connections.current(&session).await {
        return match error.downcast_ref::<PgError>() {
            // The password changed, or the role was dropped, since the user signed in.
            Some(PgError::Db(db)) if matches!(db.code.as_str(), "28P01" | "28000") => {
                connections.sign_out(&session)?;
                inertia::clear_history()?;
                toast::error("Tu sesión de PostgreSQL ya no es válida. Inicia sesión de nuevo.")?;

                Ok(redirect!(sessions::create).into_response())
            }
            Some(error) => Err(laravel::abort_with(503, connections::describe(error))),
            None => Err(error),
        };
    }

    // A tab left open on the previous connection must not act on the new one.
    let stale = request
        .header("x-connection-epoch")
        .is_some_and(|sent| connections::epoch(&session).is_some_and(|current| current != sent));

    if stale {
        // An Inertia visit reloads the page; a background request (the navigation tree) just fails.
        if request.header("x-inertia").is_none() {
            return Err(laravel::abort_with(
                409,
                "La conexión cambió en otra pestaña. Recarga la página.",
            ));
        }

        return Ok(inertia::location(request.path())?.into_response());
    }

    Ok(next.run(request).await)
}

#[middleware]
pub async fn redirect_if_connected(session: Session, request: Request, next: Next) -> Response {
    if connections::is_signed_in(&session) {
        return Redirect::to("/").into_response();
    }

    next.run(request).await
}

/// Only the login that opened the session with root access may manage connections.
#[middleware]
pub async fn ensure_root(session: Session, request: Request, next: Next) -> laravel::Result<Response> {
    laravel::abort_unless(connections::is_root(&session), 403)?;

    Ok(next.run(request).await)
}
