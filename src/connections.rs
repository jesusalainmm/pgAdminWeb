//! The PostgreSQL server each browser session is working on.
//!
//! The session keeps the credentials (encrypted with `APP_KEY`) and a few display values. The live pools stay
//! in the process, so after a restart or an idle sweep the next request reconnects from the session.

use std::sync::Arc;
use std::time::Duration;

use laravel::config::Section;
use laravel::crypt;
use laravel::prelude::*;
use pg_engine::tunnel::SshError;
use pg_engine::{ActiveConnection, ConnectionParams, PooledClient, Registry, ServerInfo, SslMode, SslOptions, catalog};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::models::ConnectionProfile;

const KEY: &str = "pg.key";
const PRINCIPAL: &str = "pg.principal";
const ACTIVE: &str = "pg.active";
const SECRET: &str = "pg.secret";
const ROOT: &str = "pg.root";
const ACCOUNT: &str = "pg.account";
const EPOCH: &str = "pg.epoch";
const VIEW: &str = "pg.view";

/// Pooled connections unused for this long are closed, even while their session goes on.
const CLOSE_UNUSED_AFTER: Duration = Duration::from_secs(5 * 60);

/// The credentials a user typed on the login form.
#[derive(Serialize, Deserialize)]
pub struct Login {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub dbname: String,
    pub ssl_mode: SslMode,
}

impl Login {
    pub fn params(&self) -> ConnectionParams {
        let mut params = ConnectionParams::new(&self.host, self.port, &self.user, &self.password);

        params.choose_database(&self.dbname);
        params.ssl = SslOptions {
            mode: self.ssl_mode,
            ..SslOptions::default()
        };

        params
    }
}

/// Which connection is active: the root's own login, or one of the profiles they saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Principal,
    Profile(i64),
}

impl Target {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "principal" => Some(Self::Principal),
            _ => value.strip_prefix("profile:")?.parse().ok().map(Self::Profile),
        }
    }

    fn to_session(self) -> String {
        match self {
            Self::Principal => "principal".to_owned(),
            Self::Profile(id) => format!("profile:{id}"),
        }
    }
}

/// What the interface shows about the active connection. It carries no secret.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionView {
    pub name: String,
    pub profile_id: Option<i64>,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub database: String,
    pub version: String,
    pub ssl: bool,
    pub color: Option<String>,
    pub read_only: bool,
    /// The SSH server the connection goes through, if any.
    #[serde(default)]
    pub via: Option<String>,
}

impl ConnectionView {
    pub fn new(name: &str, profile: Option<&ConnectionProfile>, params: &ConnectionParams, info: &ServerInfo) -> Self {
        Self {
            name: name.to_owned(),
            profile_id: profile.map(|profile| profile.id),
            host: params.host.clone(),
            port: params.port,
            user: info.session_user.clone(),
            database: info.database.clone(),
            version: info.version_text.clone(),
            ssl: info.ssl,
            color: profile.and_then(|profile| profile.color.clone()),
            read_only: params.session.read_only,
            via: params.tunnel.as_ref().map(|tunnel| tunnel.host().to_owned()),
        }
    }
}

pub fn is_signed_in(session: &Session) -> bool {
    session.has(PRINCIPAL)
}

/// Whether the login that opened this session has root access. It stays true while a root works on another profile.
pub fn is_root(session: &Session) -> bool {
    session.get::<bool>(ROOT).unwrap_or(false)
}

pub fn account_id(session: &Session) -> Option<i64> {
    session.get(ACCOUNT)
}

pub fn active_target(session: &Session) -> Target {
    session
        .get::<String>(ACTIVE)
        .and_then(|value| Target::parse(&value))
        .unwrap_or(Target::Principal)
}

pub fn view(session: &Session) -> Option<ConnectionView> {
    session.get(VIEW)
}

/// Changes whenever the connection does, so a tab left on the previous one can tell.
pub fn epoch(session: &Session) -> Option<String> {
    session.get(EPOCH)
}

pub struct Connections {
    registry: Arc<Registry>,
    reconnecting: Mutex<()>,
}

impl Connections {
    /// Starts the sweep that closes connections nobody has used for `max_idle`.
    pub fn new(max_idle: Duration) -> Self {
        let registry = Arc::new(Registry::default());
        let sweep = Arc::clone(&registry);

        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(60));

            loop {
                tick.tick().await;

                let closed = sweep.reap_idle(max_idle);

                sweep.trim(CLOSE_UNUSED_AFTER);

                if closed > 0 {
                    tracing::info!(closed, "Closed idle server connections");
                }
            }
        });

        Self {
            registry,
            reconnecting: Mutex::new(()),
        }
    }

    /// Opens the session on a login that already connected. A browser that was signed in loses its old connection.
    pub fn sign_in(
        &self,
        session: &Session,
        login: &Login,
        active: ActiveConnection,
        view: &ConnectionView,
        root: bool,
        account: Option<i64>,
    ) -> laravel::Result<()> {
        self.close(session);
        session.flush();
        session.regenerate()?;

        let key = laravel::str::random(40);

        session.put(PRINCIPAL, crypt::encrypt_string(&serde_json::to_string(login)?)?);
        session.put(ACTIVE, Target::Principal.to_session());
        session.put(ROOT, root);
        session.put(VIEW, view);
        session.put(EPOCH, laravel::str::random(16));

        if let Some(account) = account {
            session.put(ACCOUNT, account);
        }

        self.registry.set(&key, active);
        session.put(KEY, key);

        Ok(())
    }

    /// Makes `active` the session's connection and closes the previous one. `secret` is a password the user typed
    /// for a profile that doesn't keep one; reconnecting needs it.
    pub fn switch(
        &self,
        session: &Session,
        target: Target,
        active: ActiveConnection,
        view: &ConnectionView,
        secret: Option<&str>,
    ) -> laravel::Result<()> {
        let key: String = session.get(KEY).ok_or_else(|| laravel::abort(401))?;

        self.registry.set(&key, active);
        session.regenerate()?;
        session.put(ACTIVE, target.to_session());
        session.put(VIEW, view);
        session.put(EPOCH, laravel::str::random(16));

        match secret {
            Some(secret) => session.put(SECRET, crypt::encrypt_string(secret)?),
            None => session.forget(SECRET),
        }

        Ok(())
    }

    pub fn sign_out(&self, session: &Session) -> laravel::Result<()> {
        self.close(session);
        session.invalidate()?;

        Ok(())
    }

    /// The live connection of this session, reconnecting from the session's credentials if the process lost it.
    pub async fn current(&self, session: &Session) -> laravel::Result<Arc<ActiveConnection>> {
        let key: String = session.get(KEY).ok_or_else(|| laravel::abort(401))?;

        if let Some(active) = self.registry.get(&key) {
            return Ok(active);
        }

        // Concurrent requests after a restart would each reconnect, and `set` closes the previous pool.
        let _reconnecting = self.reconnecting.lock().await;

        if let Some(active) = self.registry.get(&key) {
            return Ok(active);
        }

        let active = ActiveConnection::open(self.session_params(session).await?).await?;

        Ok(self.registry.set(&key, active))
    }

    /// A connection to `database`. Only databases that exist are opened, so a URL can't make the server
    /// build a pool for any name it likes.
    pub async fn database_client(&self, session: &Session, database: &str) -> laravel::Result<PooledClient> {
        let active = self.on_database(session, database).await?;

        Ok(active.client(Some(database)).await?)
    }

    /// The session's connection, once `database` is known to be one of its server's (404 otherwise).
    pub async fn on_database(&self, session: &Session, database: &str) -> laravel::Result<Arc<ActiveConnection>> {
        let active = self.current(session).await?;

        identifier(database)?;

        if database != active.default_database() {
            let known = catalog::database_exists(&*active.client(None).await?, database).await?;

            laravel::abort_unless(known, 404)?;
        }

        Ok(active)
    }

    /// Who the SQL history and the bookmarks belong to: the login that signed in, whatever connection it works on.
    pub fn owner(&self, session: &Session) -> laravel::Result<String> {
        let login = self.principal(session)?;

        Ok(format!("{}:{} {}", login.host, login.port, login.user))
    }

    /// The login of the session's own user, as typed on the login form.
    pub fn principal(&self, session: &Session) -> laravel::Result<Login> {
        let sealed: String = session.get(PRINCIPAL).ok_or_else(|| laravel::abort(401))?;

        Ok(serde_json::from_str(&crypt::decrypt_string(&sealed)?)?)
    }

    /// How the live connection was made, for work that opens connections of its own. They share its SSH tunnel.
    pub async fn active_params(&self, session: &Session) -> laravel::Result<ConnectionParams> {
        Ok(self.current(session).await?.params().clone())
    }

    /// The same, built anew from what the session holds: what reconnecting starts from.
    async fn session_params(&self, session: &Session) -> laravel::Result<ConnectionParams> {
        match active_target(session) {
            Target::Principal => Ok(self.principal(session)?.params()),
            Target::Profile(id) => {
                let account = account_id(session).ok_or_else(|| laravel::abort(403))?;
                let profile = ConnectionProfile::query()
                    .filter(ConnectionProfile::id.eq(id) & ConnectionProfile::account_id.eq(account))
                    .first_or_fail()
                    .await?;
                let secret = session
                    .get::<String>(SECRET)
                    .map(|sealed| crypt::decrypt_string(&sealed))
                    .transpose()?;

                profile.params(secret.as_deref()).map_err(laravel::Error::msg)
            }
        }
    }

    /// Closes the connections nobody has used for `max_idle`. The background sweep does this on its own.
    pub fn close_idle(&self, max_idle: Duration) -> usize {
        self.registry.reap_idle(max_idle)
    }

    fn close(&self, session: &Session) {
        if let Some(key) = session.get::<String>(KEY) {
            self.registry.remove(&key);
        }
    }
}

/// A database, schema or object name taken from a URL. Anything PostgreSQL could not have as a name is a 404.
pub fn identifier(value: &str) -> laravel::Result<&str> {
    laravel::abort_if(value.is_empty() || value.len() > 255 || value.contains('\0'), 404)?;

    Ok(value)
}

/// The id a browser tab gives its editor connection: what `crypto.getRandomValues` makes, and nothing longer.
pub fn tab_id(value: &str) -> laravel::Result<&str> {
    let fits = (8..=64).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_alphanumeric());

    laravel::abort_unless(fits, 422)?;

    Ok(value)
}

/// A message for the person at the login form. It never contains the password.
pub fn describe(error: &pg_engine::Error) -> String {
    use pg_engine::Error;

    match error {
        Error::Db(db) => match db.code.as_str() {
            "28P01" | "28000" => "Usuario o contraseña incorrectos.".to_owned(),
            "3D000" => "La base de datos no existe.".to_owned(),
            "53300" => "El servidor no admite más conexiones.".to_owned(),
            "57P03" => "El servidor está arrancando; vuelve a intentarlo en unos segundos.".to_owned(),
            _ => db.message.clone(),
        },
        Error::Connect(message) => format!("No se pudo conectar con el servidor: {message}"),
        Error::Tls(message) => format!("Falló la conexión segura: {message}"),
        Error::Invalid(message) => format!("Datos de conexión no válidos: {message}"),
        Error::Ssh(error) => describe_ssh(error),
    }
}

fn describe_ssh(error: &SshError) -> String {
    match error {
        SshError::Unreachable(reason) => format!("No se pudo conectar con el servidor SSH: {reason}"),
        SshError::HostKeyChanged(key) => format!(
            "El servidor SSH presenta otra huella ({} {}). Puede que lo hayan reinstalado o que alguien esté \
             interceptando la conexión: compruébalo antes de aceptarla.",
            key.algorithm, key.fingerprint
        ),
        SshError::Rejected => "El servidor SSH rechazó el usuario, la contraseña o la clave.".to_owned(),
        SshError::UnreadableKey(_) => {
            "No se pudo leer la clave privada SSH. Comprueba que esté completa y la frase de paso.".to_owned()
        }
        SshError::ForwardingDenied => {
            "El servidor SSH no permite reenviar conexiones a ese destino (AllowTcpForwarding).".to_owned()
        }
        SshError::TargetUnreachable { host, port } => {
            format!("El servidor SSH no puede conectar con {host}:{port}.")
        }
    }
}

#[laravel::container::singleton]
async fn connections(config: Section<crate::config::pgweb::Pgweb>) -> laravel::Result<Connections> {
    Ok(Connections::new(Duration::from_secs(config.idle_minutes.max(1) * 60)))
}
