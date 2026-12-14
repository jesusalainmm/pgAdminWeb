//! What outlives the request that asked for it: a download waiting to be taken and an import that is running. Both
//! live in the process, like the connections, and belong to the login that asked for them.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use pg_engine::Canceller;
use pg_engine::export::Chunks;
use pg_engine::import::{Failure, Progress, Snapshot};
use serde::Serialize;

/// How long a download waits to be taken before its query is cancelled.
const WAIT: Duration = Duration::from_secs(60);
/// How long the outcome of an import can still be read once it has ended.
const KEEP: Duration = Duration::from_secs(10 * 60);
/// Each waiting download holds a connection to the server.
const MAX_WAITING: usize = 4;
/// Each running import holds a connection and its whole file.
const MAX_RUNNING: usize = 2;
const MAX_RUNNING_TOTAL: usize = 6;

/// A download whose query has started.
pub struct Prepared {
    pub name: String,
    pub chunks: Chunks,
}

struct Waiting {
    owner: String,
    prepared: Prepared,
}

struct Import {
    owner: String,
    progress: Arc<Progress>,
    canceller: Canceller,
    /// Set when the import ends, with why it failed if it did.
    ended: Mutex<Option<Option<Failure>>>,
}

#[derive(Debug, Serialize)]
pub struct Status {
    /// `running`, `done` or `failed`.
    pub state: &'static str,
    pub progress: Snapshot,
    pub failure: Option<Failure>,
}

#[derive(Default)]
pub struct Transfers {
    waiting: Arc<Mutex<HashMap<String, Waiting>>>,
    imports: Arc<Mutex<HashMap<String, Arc<Import>>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Transfers {
    /// Whether another download fits, asked before its query runs.
    pub fn may_prepare(&self, owner: &str) -> bool {
        lock(&self.waiting)
            .values()
            .filter(|waiting| waiting.owner == owner)
            .count()
            < MAX_WAITING
    }

    /// Keeps a download until it is taken, and returns the ticket that takes it.
    pub fn hold(&self, owner: String, prepared: Prepared) -> String {
        let ticket = laravel::str::random(40);

        lock(&self.waiting).insert(ticket.clone(), Waiting { owner, prepared });

        let waiting = Arc::clone(&self.waiting);
        let expired = ticket.clone();

        tokio::spawn(async move {
            tokio::time::sleep(WAIT).await;
            // Dropping the stream cancels its query.
            lock(&waiting).remove(&expired);
        });

        ticket
    }

    /// The download of a ticket, once: only for who asked for it.
    pub fn take(&self, ticket: &str, owner: &str) -> Option<Prepared> {
        let mut waiting = lock(&self.waiting);

        waiting.get(ticket).filter(|held| held.owner == owner)?;
        waiting.remove(ticket).map(|held| held.prepared)
    }

    /// Runs `work` on its own, so that it goes on whatever happens to the request that asked for it.
    pub fn start<F>(
        &self,
        owner: String,
        progress: Arc<Progress>,
        canceller: Canceller,
        work: F,
    ) -> Result<String, &'static str>
    where
        F: Future<Output = Result<(), Failure>> + Send + 'static,
    {
        let id = laravel::str::random(40);
        let import = Arc::new(Import {
            owner,
            progress,
            canceller,
            ended: Mutex::new(None),
        });

        {
            let mut imports = lock(&self.imports);
            let running = imports.values().filter(|known| lock(&known.ended).is_none());
            let (mine, all) = running.fold((0, 0), |(mine, all), known| {
                (mine + usize::from(known.owner == import.owner), all + 1)
            });

            if mine >= MAX_RUNNING || all >= MAX_RUNNING_TOTAL {
                return Err("Ya hay importaciones en curso: espera a que terminen o cancélalas.");
            }

            imports.insert(id.clone(), Arc::clone(&import));
        }

        let imports = Arc::clone(&self.imports);
        let key = id.clone();

        tokio::spawn(async move {
            // In a task of its own, so that a panic still leaves an outcome to read.
            let failure = match tokio::spawn(work).await {
                Ok(outcome) => outcome.err(),
                Err(error) => {
                    tracing::error!(%error, "An import stopped unexpectedly");

                    Some(Failure::new("La importación se detuvo por un error inesperado."))
                }
            };

            *lock(&import.ended) = Some(failure);
            tokio::time::sleep(KEEP).await;
            lock(&imports).remove(&key);
        });

        Ok(id)
    }

    fn find(&self, id: &str, owner: &str) -> Option<Arc<Import>> {
        lock(&self.imports)
            .get(id)
            .filter(|import| import.owner == owner)
            .cloned()
    }

    pub fn status(&self, id: &str, owner: &str) -> Option<Status> {
        let import = self.find(id, owner)?;
        let ended = lock(&import.ended).clone();

        Some(Status {
            state: match &ended {
                None => "running",
                Some(None) => "done",
                Some(Some(_)) => "failed",
            },
            progress: import.progress.snapshot(),
            failure: ended.flatten(),
        })
    }

    /// Asks a running import to stop. Returns whether there is such an import.
    pub async fn cancel(&self, id: &str, owner: &str) -> bool {
        let Some(import) = self.find(id, owner) else {
            return false;
        };

        if lock(&import.ended).is_none() {
            import.progress.cancel();

            if let Err(error) = import.canceller.cancel().await {
                tracing::debug!(%error, "Could not cancel the statement of an import");
            }
        }

        true
    }
}

#[laravel::container::singleton]
async fn transfers() -> laravel::Result<Transfers> {
    Ok(Transfers::default())
}
