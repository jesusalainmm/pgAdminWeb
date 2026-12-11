use laravel::inertia::{self, Props, props};
use laravel::prelude::*;

use crate::connections;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    // Reads only what the session already holds: no query runs on every request.
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let session = request.session().ok();

        Ok(props! {
            name => laravel::config().app.name.clone(),
            status => session.and_then(|session| session.get::<String>("status")),
            connection => session.and_then(connections::view),
            isRoot => session.is_some_and(connections::is_root),
            epoch => session.and_then(connections::epoch),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
