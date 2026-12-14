use laravel::http::Response;
use laravel::prelude::*;
use pg_engine::monitor::Signal;

use crate::connections::Connections;
use crate::http::handlers::activity;

/// `pg_cancel_backend`: stops what the process is running and keeps its session.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(pid): Params<i32>,
) -> laravel::Result<Response> {
    activity::send(&session, &connections, pid, Signal::Cancel).await
}
