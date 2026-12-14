//! The server's activity and statistics. No check of its own: PostgreSQL hides what a role may not see and
//! refuses the signals it may not send.

use laravel::http::{IntoResponse, Response};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::Client;
use pg_engine::monitor::{
    self, DatabaseStats, Io, Locks, Outcome, Replication, ServerStats, Session as Backend, Signal,
};
use serde::{Deserialize, Serialize};

use crate::connections::Connections;
use crate::http::middleware;
use crate::http::postgres::refused;
use crate::http::toast;

#[derive(Clone, Copy, Default, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum View {
    #[default]
    Sessions,
    Locks,
    Databases,
    Io,
    Server,
    Replication,
}

#[laravel::query]
pub struct Looking {
    #[default]
    view: View,
    /// Also the server's own processes, in the list of sessions.
    #[default]
    background: bool,
}

/// What the view being looked at shows. Only that one is read.
#[derive(Serialize)]
#[serde(tag = "view", rename_all = "camelCase")]
enum Snapshot {
    Sessions { sessions: Vec<Backend>, background: bool },
    Locks(Locks),
    Databases { databases: Vec<DatabaseStats> },
    Io(Io),
    Server(Box<ServerStats>),
    Replication(Replication),
}

async fn read(client: &Client, looking: &Looking) -> pg_engine::Result<Snapshot> {
    Ok(match looking.view {
        View::Sessions => Snapshot::Sessions {
            sessions: monitor::sessions(client, looking.background).await?,
            background: looking.background,
        },
        View::Locks => Snapshot::Locks(monitor::locks(client).await?),
        View::Databases => Snapshot::Databases {
            databases: monitor::databases(client).await?,
        },
        View::Io => Snapshot::Io(monitor::io(client).await?),
        View::Server => Snapshot::Server(Box::new(monitor::server(client).await?)),
        View::Replication => Snapshot::Replication(monitor::replication(client).await?),
    })
}

pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    Query(looking): Query<Looking>,
) -> laravel::Result<Page> {
    let client = connections.current(&session).await?.client(None).await?;

    Ok(inertia::render(
        "Activity/Index",
        props! { snapshot => read(&client, &looking).await? },
    ))
}

/// Sends `signal` to the process `pid` and says what came of it.
pub async fn send(session: &Session, connections: &Connections, pid: i32, signal: Signal) -> laravel::Result<Response> {
    let client = connections.current(session).await?.client(None).await?;
    let outcome = monitor::signal(&client, pid, signal)
        .await
        .map_err(|error| refused(error, "form"))?;

    match outcome {
        Outcome::Sent => {
            toast::success(&match signal {
                Signal::Cancel => format!("Se pidió cancelar la consulta del proceso {pid}."),
                Signal::Terminate => format!("Se pidió terminar la sesión del proceso {pid}."),
            })?;

            Ok(Redirect::back().into_response())
        }
        Outcome::Gone => {
            toast::error(&format!("El proceso {pid} ya había terminado."))?;

            Ok(middleware::refused(Redirect::back()))
        }
        Outcome::Own => invalid!(form => "Esa es la conexión con la que se está haciendo esta petición."),
    }
}

/// `pg_terminate_backend`.
pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params(pid): Params<i32>,
) -> laravel::Result<Response> {
    send(&session, &connections, pid, Signal::Terminate).await
}
