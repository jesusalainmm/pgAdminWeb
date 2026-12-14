use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use deadpool::Runtime;
use deadpool::managed::{self, Metrics, PoolError, RecycleError, RecycleResult};

use crate::connect::{Client, ServerInfo, connect};
use crate::error::{Error, Result};
use crate::params::ConnectionParams;
use crate::sql::{EditorSession, TransactionState};

/// Connections kept per database. A page loads its data and the navigation tree in parallel, so one is too few.
const POOL_SIZE: usize = 4;
const WAIT_FOR_A_FREE_CONNECTION: Duration = Duration::from_secs(10);
/// Databases with a pool at once. Browsing the tree opens one per database, so the least recently used one is
/// closed past this number instead of letting a server with hundreds of databases exhaust its connections.
const MAX_POOLS: usize = 12;
/// Editor tabs with a connection of their own at once. Past this, one without a transaction open is closed.
const MAX_EDITORS: usize = 8;

pub struct Manager {
    params: ConnectionParams,
}

impl managed::Manager for Manager {
    type Type = Client;
    type Error = Error;

    async fn create(&self) -> Result<Client> {
        connect(&self.params).await
    }

    async fn recycle(&self, client: &mut Client, _metrics: &Metrics) -> RecycleResult<Error> {
        if client.is_closed() {
            return Err(RecycleError::message("the connection was closed"));
        }

        Ok(())
    }
}

pub type Pool = managed::Pool<Manager>;
pub type PooledClient = managed::Object<Manager>;

/// The server a browser session is working on: one login, with a pool of connections per database.
pub struct ActiveConnection {
    params: ConnectionParams,
    info: Arc<ServerInfo>,
    pools: Mutex<HashMap<String, (Pool, Instant)>>,
    /// By editor tab and database.
    editors: Mutex<HashMap<(String, String), Arc<EditorSession>>>,
    last_used: Mutex<Instant>,
}

/// The editor session of a tab, and whether the one it had was lost along with its transaction.
pub struct Editor {
    pub session: Arc<EditorSession>,
    pub lost_transaction: bool,
}

impl ActiveConnection {
    /// Connects to prove the login works, and keeps that connection in the pool for the first request.
    ///
    /// Without a database chosen, it settles on the first one the login can enter, so a role that can't use
    /// `postgres` still gets in and sees the databases it has.
    pub async fn open(params: ConnectionParams) -> Result<Self> {
        let candidates = params.database_candidates();

        Self::open_among(params, candidates).await
    }

    /// `open` with the databases to try spelled out. Only refusals about the database move on to the next one.
    pub async fn open_among(mut params: ConnectionParams, candidates: Vec<String>) -> Result<Self> {
        let mut first_refusal = None;

        for database in candidates {
            let pool = build_pool(&params, &database)?;

            match checkout(&pool).await {
                Ok(client) => {
                    let info = Arc::clone(client.info());

                    drop(client);
                    params.dbname.clone_from(&database);
                    params.database_chosen = true;

                    return Ok(Self {
                        editors: Mutex::default(),
                        pools: Mutex::new(HashMap::from([(database, (pool, Instant::now()))])),
                        last_used: Mutex::new(Instant::now()),
                        params,
                        info,
                    });
                }
                Err(Error::Db(refusal)) if !params.database_chosen && refuses_this_database(&refusal.code) => {
                    pool.close();
                    first_refusal.get_or_insert(Error::Db(refusal));
                }
                Err(error) => return Err(error),
            }
        }

        // Only an empty list gets here without a refusal to report.
        Err(first_refusal.unwrap_or_else(|| Error::Connect("no database to connect to".to_owned())))
    }

    pub fn info(&self) -> &Arc<ServerInfo> {
        &self.info
    }

    /// How this connection was made, tunnel included, for work that opens connections of its own.
    pub fn params(&self) -> &ConnectionParams {
        &self.params
    }

    /// The login's own database, which is where the user lands.
    pub fn default_database(&self) -> &str {
        &self.params.dbname
    }

    /// A connection to `database`, or to the login's own when it is `None`.
    pub async fn client(&self, database: Option<&str>) -> Result<PooledClient> {
        *lock(&self.last_used) = Instant::now();

        let pool = self.pool(database.unwrap_or(&self.params.dbname))?;

        checkout(&pool).await
    }

    /// The editor connection of `tab` on `database`, opening one when there is none or the server closed it.
    pub async fn editor(&self, tab: &str, database: &str) -> Result<Editor> {
        *lock(&self.last_used) = Instant::now();

        let key = (tab.to_owned(), database.to_owned());
        let mut lost_transaction = false;

        {
            let mut editors = lock(&self.editors);

            if let Some(session) = editors.get(&key) {
                if !session.is_closed() {
                    return Ok(Editor {
                        session: Arc::clone(session),
                        lost_transaction: false,
                    });
                }

                lost_transaction = session.state() != TransactionState::Idle;
                editors.remove(&key);
            }
        }

        let session = Arc::new(EditorSession::open(&self.params.with_database(database)).await?);
        let mut editors = lock(&self.editors);

        if editors.len() >= MAX_EDITORS {
            // Closing one with a transaction open would undo it behind the person's back.
            let oldest = editors
                .iter()
                .filter(|(_, session)| session.state() == TransactionState::Idle && !session.is_running())
                .max_by_key(|(_, session)| session.idle_for())
                .map(|(key, _)| key.clone());
            let Some(oldest) = oldest else {
                return Err(Error::Invalid(
                    "Hay demasiadas pestañas con transacciones abiertas: confirma o deshaz alguna.".to_owned(),
                ));
            };

            editors.remove(&oldest);
        }

        editors.insert(key, Arc::clone(&session));

        Ok(Editor {
            session,
            lost_transaction,
        })
    }

    /// The editor session of `tab` on `database`, if it has one.
    pub fn open_editor(&self, tab: &str, database: &str) -> Option<Arc<EditorSession>> {
        lock(&self.editors).get(&(tab.to_owned(), database.to_owned())).cloned()
    }

    /// Closes the editor connection of a tab. A transaction it had open is rolled back by the server.
    pub fn close_editor(&self, tab: &str, database: &str) {
        lock(&self.editors).remove(&(tab.to_owned(), database.to_owned()));
    }

    /// Closes the pool of `database` and forgets it, before the database is dropped or its connections are in the way.
    pub fn release_database(&self, database: &str) {
        // Editors first, the login's own database too: they aren't needed to browse it.
        lock(&self.editors).retain(|(_, open), _| open != database);

        if database == self.params.dbname {
            return;
        }

        if let Some((pool, _)) = lock(&self.pools).remove(database) {
            pool.close();
        }
    }

    pub fn idle_for(&self) -> Duration {
        lock(&self.last_used).elapsed()
    }

    /// Closes the pooled connections left unused that long, and returns how many. Every database the tree opened
    /// keeps some, while the server has a limited number to give.
    pub fn trim(&self, unused_for: Duration) -> usize {
        lock(&self.pools)
            .values()
            .map(|(pool, _)| pool.retain(|_, metrics| metrics.last_used() < unused_for).removed.len())
            .sum()
    }

    /// Closes every pool and editor. Connections that are in use close when their request ends.
    pub fn close(&self) {
        lock(&self.editors).clear();

        for (pool, _) in lock(&self.pools).values() {
            pool.close();
        }
    }

    fn pool(&self, database: &str) -> Result<Pool> {
        let mut pools = lock(&self.pools);

        if let Some((pool, used)) = pools.get_mut(database) {
            *used = Instant::now();

            return Ok(pool.clone());
        }

        if pools.len() >= MAX_POOLS {
            let oldest = pools
                .iter()
                .filter(|(name, _)| **name != self.params.dbname)
                .min_by_key(|(_, (_, used))| *used)
                .map(|(name, _)| name.clone());

            if let Some((evicted, _)) = oldest.and_then(|name| pools.remove(&name)) {
                evicted.close();
            }
        }

        let pool = build_pool(&self.params, database)?;
        pools.insert(database.to_owned(), (pool.clone(), Instant::now()));

        Ok(pool)
    }
}

/// Errors that say "not this database" rather than "not this login": it doesn't exist, the role lacks `CONNECT`,
/// or `pg_hba.conf` has no rule for it.
fn refuses_this_database(code: &str) -> bool {
    matches!(code, "3D000" | "42501" | "28000")
}

fn build_pool(params: &ConnectionParams, database: &str) -> Result<Pool> {
    let manager = Manager {
        params: params.with_database(database),
    };

    Pool::builder(manager)
        .max_size(POOL_SIZE)
        .wait_timeout(Some(WAIT_FOR_A_FREE_CONNECTION))
        .runtime(Runtime::Tokio1)
        .build()
        .map_err(|error| Error::Connect(format!("can't create the connection pool: {error}")))
}

async fn checkout(pool: &Pool) -> Result<PooledClient> {
    pool.get().await.map_err(|error| match error {
        PoolError::Backend(error) => error,
        PoolError::Timeout(_) => Error::Connect("every connection is busy; try again in a moment".to_owned()),
        other => Error::Connect(other.to_string()),
    })
}

/// The active connection of each browser session, by session id.
#[derive(Default)]
pub struct Registry {
    connections: Mutex<HashMap<String, Arc<ActiveConnection>>>,
}

impl Registry {
    /// Makes `connection` the one for `session`, closing whatever it had before. A session has one at a time.
    pub fn set(&self, session: &str, connection: ActiveConnection) -> Arc<ActiveConnection> {
        let connection = Arc::new(connection);

        if let Some(previous) = lock(&self.connections).insert(session.to_owned(), Arc::clone(&connection)) {
            previous.close();
        }

        connection
    }

    pub fn get(&self, session: &str) -> Option<Arc<ActiveConnection>> {
        lock(&self.connections).get(session).cloned()
    }

    pub fn remove(&self, session: &str) {
        if let Some(connection) = lock(&self.connections).remove(session) {
            connection.close();
        }
    }

    /// `ActiveConnection::trim` on every session.
    pub fn trim(&self, unused_for: Duration) -> usize {
        lock(&self.connections)
            .values()
            .map(|connection| connection.trim(unused_for))
            .sum()
    }

    /// Closes the connections nobody has used for `max_idle`, and returns how many that was.
    pub fn reap_idle(&self, max_idle: Duration) -> usize {
        let mut connections = lock(&self.connections);
        let before = connections.len();

        connections.retain(|_, connection| {
            let keep = connection.idle_for() < max_idle;

            if !keep {
                connection.close();
            }

            keep
        });

        before - connections.len()
    }

    pub fn len(&self) -> usize {
        lock(&self.connections).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A panic while holding these locks leaves the data usable, so it isn't worth failing every later request.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::refuses_this_database;

    #[test]
    fn only_refusals_about_the_database_make_it_try_another() {
        for code in ["3D000", "42501", "28000"] {
            assert!(refuses_this_database(code), "{code}");
        }

        // A wrong password or a role that can't log in is the same on every database.
        for code in ["28P01", "53300", "57P03"] {
            assert!(!refuses_this_database(code), "{code}");
        }
    }
}
