use laravel::config::Section;
use laravel::http::{IntoResponse, Method, Next, Request, Response, middleware};
use laravel::prelude::*;

use crate::audit::{self, Actor};
use crate::config::pgweb::Pgweb;
use crate::connections::Connections;

/// Marks a response rendered from an error. A refused form answers with the same redirect as one that worked, and
/// its messages only reach the session after this middleware has run, so the status says nothing.
#[derive(Clone, Copy)]
pub struct Refused;

/// For the handlers that say no with something other than an error: a toast, or a reply the page reads.
pub fn refused(response: impl IntoResponse) -> Response {
    let mut response = response.into_response();

    response.extensions_mut().insert(Refused);
    response
}

/// Whether a request is written down here. Signing in and running SQL are recorded by their handlers, which know
/// more; the rest of those left out change no data: drawings, history, bookmarks, built queries, plans (whatever
/// EXPLAIN ANALYZE runs is rolled back) and trying a connection out.
pub fn changes(method: &Method, path: &str) -> bool {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return false;
    }

    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();

    !matches!(
        segments.as_slice(),
        ["login"]
            | ["sql", ..]
            | ["connection-tests"]
            | ["ssh-host-keys"]
            | ["databases", _, "sql", "explanations"]
            | ["databases", _, "sql"]
            | ["databases", _, "sql", "cancellations"]
            | ["databases", _, "designer", "layout"]
            | ["databases", _, "query-builder", "queries"]
    )
}

#[middleware]
pub async fn audit_changes(
    session: Session,
    connections: Inject<Connections>,
    config: Section<Pgweb>,
    request: Request,
    next: Next,
) -> Response {
    if !config.audit || !changes(request.method(), request.path()) {
        return next.run(request).await;
    }

    // Read before the handler runs: signing out forgets who was there.
    let actor = Actor::of(&session, &connections);
    let method = request.method().to_string();
    let path = request.path().to_owned();
    let ip = request.ip();
    let response = next.run(request).await;

    if let Some(actor) = actor {
        let status = response.status();
        let refused =
            response.extensions().get::<Refused>().is_some() || status.is_client_error() || status.is_server_error();
        let mut event = actor.did(ip, audit::action(&method, &path), !refused);

        event.target = path;
        audit::record(&config, event).await;
    }

    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_private_notes_are_left_out() {
        assert!(!changes(&Method::GET, "/databases/a"));
        assert!(!changes(&Method::POST, "/login"));
        assert!(!changes(&Method::POST, "/databases/a/sql"));
        assert!(!changes(&Method::DELETE, "/sql/history"));
        assert!(!changes(&Method::POST, "/connection-tests"));
        assert!(!changes(&Method::POST, "/databases/a/designer/layout"));
        assert!(changes(&Method::POST, "/logout"));
        assert!(changes(&Method::POST, "/databases/a/sql/changes"));
        // A relation called `sql` is not the editor.
        assert!(changes(&Method::DELETE, "/databases/a/schemas/b/tables/sql"));
    }
}
