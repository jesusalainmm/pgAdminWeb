use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio_postgres::config::SslMode as PgSslMode;
use tokio_postgres::tls::MakeTlsConnect;
use tokio_postgres::{AsyncMessage, CancelToken, Config, NoTls, Socket};
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::error::{Error, Result};
use crate::params::{ConnectionParams, SessionOptions, SslMode};
use crate::secret::Secret;
use crate::tls;
use crate::version::{Capabilities, ServerVersion, Support};

/// What the server tells about itself and about the login, read once when a connection opens.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub version: ServerVersion,
    /// The server's own text, such as `17.12`.
    pub version_text: String,
    pub support: Support,
    pub capabilities: Capabilities,
    pub session_user: String,
    pub database: String,
    pub is_superuser: bool,
    /// Whether this connection is encrypted.
    pub ssl: bool,
}

const SERVER_INFO_SQL: &str = "
    SELECT current_setting('server_version_num')::int4,
           current_setting('server_version'),
           session_user::text,
           current_database()::text,
           COALESCE((SELECT rolsuper FROM pg_catalog.pg_roles WHERE rolname = session_user), false),
           COALESCE((SELECT ssl FROM pg_catalog.pg_stat_ssl WHERE pid = pg_backend_pid()), false)";

/// An open connection to a PostgreSQL server.
pub struct Client {
    inner: tokio_postgres::Client,
    tls: Option<MakeRustlsConnect>,
    info: Arc<ServerInfo>,
}

impl Client {
    pub fn info(&self) -> &Arc<ServerInfo> {
        &self.info
    }

    /// Asks the server to cancel the statement this connection is running.
    pub async fn cancel(&self) -> Result<()> {
        self.canceller().cancel().await
    }

    /// What cancels this connection's statement without borrowing the connection, which whoever runs it holds.
    pub fn canceller(&self) -> Canceller {
        Canceller {
            token: self.inner.cancel_token(),
            tls: self.tls.clone(),
        }
    }

    /// Whether the login is a superuser, or a member of one of the roles that count as one
    /// (managed services such as RDS have no real superuser, only `rds_superuser`).
    pub async fn is_root(&self, extra_roles: &[String]) -> Result<bool> {
        if self.info.is_superuser {
            return Ok(true);
        }

        if extra_roles.is_empty() {
            return Ok(false);
        }

        let row = self
            .inner
            .query_one(
                "SELECT EXISTS (
                     SELECT 1 FROM pg_catalog.pg_roles r
                      WHERE r.rolname = ANY($1::text[])
                        AND pg_catalog.pg_has_role(session_user, r.oid, 'MEMBER'))",
                &[&extra_roles],
            )
            .await?;

        Ok(row.get(0))
    }
}

#[derive(Clone)]
pub struct Canceller {
    token: CancelToken,
    tls: Option<MakeRustlsConnect>,
}

impl Canceller {
    pub async fn cancel(&self) -> Result<()> {
        match &self.tls {
            Some(tls) => self.token.cancel_query(tls.clone()).await,
            None => self.token.cancel_query(NoTls).await,
        }
        .map_err(Error::from)
    }
}

/// What the server says beside its answers: `RAISE NOTICE`, warnings.
#[derive(Debug, Clone, Serialize)]
pub struct Notice {
    pub severity: String,
    pub message: String,
    pub detail: Option<String>,
}

impl fmt::Debug for Client {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Client")
            .field("session_user", &self.info.session_user)
            .field("database", &self.info.database)
            .field("server", &self.info.version_text)
            .finish_non_exhaustive()
    }
}

impl Deref for Client {
    type Target = tokio_postgres::Client;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for Client {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

/// Connects, reads the server's identity and applies the session options.
pub async fn connect(params: &ConnectionParams) -> Result<Client> {
    establish(params, None).await
}

/// `connect`, keeping the notices the server sends, in the order it sends them.
pub async fn connect_with_notices(params: &ConnectionParams) -> Result<(Client, UnboundedReceiver<Notice>)> {
    let (sender, receiver) = unbounded_channel();
    let client = establish(params, Some(sender)).await?;

    Ok((client, receiver))
}

async fn establish(params: &ConnectionParams, notices: Option<UnboundedSender<Notice>>) -> Result<Client> {
    params.validate()?;

    let result = if params.ssl.mode == SslMode::Allow {
        // libpq's `allow`: plain first, TLS if that fails. The error worth showing is the last one...
        match attempt(params, SslMode::Disable, notices.clone()).await {
            Ok(client) => Ok(client),
            Err(_) => attempt(params, SslMode::Require, notices).await,
        }
    } else {
        attempt(params, params.ssl.mode, notices).await
    };

    result.map_err(|error| redact(error, &params.password))
}

async fn attempt(params: &ConnectionParams, mode: SslMode, notices: Option<UnboundedSender<Notice>>) -> Result<Client> {
    let config = pg_config(params, mode);

    let (inner, tls) = if mode == SslMode::Disable {
        (open(&config, NoTls, params, notices).await?, None)
    } else {
        let tls = tls::connector(&params.ssl)?;
        (open(&config, tls.clone(), params, notices).await?, Some(tls))
    };

    let info = server_info(&inner).await?;
    apply_session_options(&inner, &params.session).await?;

    Ok(Client {
        inner,
        tls,
        info: Arc::new(info),
    })
}

fn pg_config(params: &ConnectionParams, mode: SslMode) -> Config {
    let mut config = Config::new();

    config
        .host(&params.host)
        .port(params.port)
        .user(&params.user)
        .password(params.password.expose())
        .dbname(&params.dbname)
        .application_name(&params.application_name)
        .connect_timeout(params.connect_timeout)
        .ssl_mode(match mode {
            SslMode::Disable => PgSslMode::Disable,
            SslMode::Prefer => PgSslMode::Prefer,
            SslMode::Allow | SslMode::Require | SslMode::VerifyCa | SslMode::VerifyFull => PgSslMode::Require,
        });

    config
}

async fn open<T>(
    config: &Config,
    tls: T,
    params: &ConnectionParams,
    notices: Option<UnboundedSender<Notice>>,
) -> Result<tokio_postgres::Client>
where
    T: MakeTlsConnect<Socket> + Send + 'static,
    T::Stream: Send + 'static,
{
    // The config's connect_timeout covers the TCP connection only; this one covers TLS and login too...
    let connecting = tokio::time::timeout(params.connect_timeout, config.connect(tls));

    let (client, mut connection) = match connecting.await {
        Ok(result) => result?,
        Err(_) => return Err(timed_out(params)),
    };

    tokio::spawn(async move {
        // Polled by hand so that notices reach whoever wants them: a plain `await` only logs them.
        while let Some(message) = std::future::poll_fn(|context| connection.poll_message(context)).await {
            match message {
                Ok(AsyncMessage::Notice(notice)) => {
                    if let Some(sender) = &notices {
                        sender
                            .send(Notice {
                                severity: notice.severity().to_owned(),
                                message: notice.message().to_owned(),
                                detail: notice.detail().map(str::to_owned),
                            })
                            .ok();
                    }
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::debug!(%error, "postgres connection closed with an error");
                    break;
                }
            }
        }
    });

    Ok(client)
}

fn timed_out(params: &ConnectionParams) -> Error {
    Error::Connect(format!(
        "timed out after {}s connecting to {}:{}",
        params.connect_timeout.as_secs(),
        params.host,
        params.port
    ))
}

async fn server_info(client: &tokio_postgres::Client) -> Result<ServerInfo> {
    let row = client.query_one(SERVER_INFO_SQL, &[]).await?;

    let version = ServerVersion::from_num(row.get::<_, i32>(0).unsigned_abs());

    Ok(ServerInfo {
        version,
        version_text: row.get(1),
        support: version.support(),
        capabilities: Capabilities::for_version(version),
        session_user: row.get(2),
        database: row.get(3),
        is_superuser: row.get(4),
        ssl: row.get(5),
    })
}

async fn apply_session_options(client: &tokio_postgres::Client, options: &SessionOptions) -> Result<()> {
    if options.read_only {
        set(client, "default_transaction_read_only", "on").await?;
    }

    if let Some(timeout) = options.statement_timeout {
        set(client, "statement_timeout", &timeout_value(timeout)).await?;
    }

    if let Some(search_path) = &options.search_path {
        set(client, "search_path", search_path).await?;
    }

    Ok(())
}

/// `SET` can't take parameters, but `set_config` can, so nothing here is spliced into SQL.
async fn set(client: &tokio_postgres::Client, name: &str, value: &str) -> Result<()> {
    client
        .execute("SELECT pg_catalog.set_config($1, $2, false)", &[&name, &value])
        .await?;

    Ok(())
}

fn timeout_value(timeout: Duration) -> String {
    format!("{}ms", timeout.as_millis())
}

fn redact(error: Error, password: &Secret) -> Error {
    match error {
        Error::Connect(message) => Error::Connect(password.redact(&message)),
        Error::Tls(message) => Error::Tls(password.redact(&message)),
        Error::Db(mut db) => {
            db.message = password.redact(&db.message);
            db.detail = db.detail.map(|detail| password.redact(&detail));
            Error::Db(db)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::DbError;

    #[test]
    fn timeouts_are_sent_in_milliseconds() {
        assert_eq!(timeout_value(Duration::from_secs(30)), "30000ms");
    }

    #[test]
    fn errors_never_echo_the_password() {
        let password = Secret::new("hunter2");

        let connect = redact(Error::Connect("login with hunter2 failed".to_owned()), &password);
        assert_eq!(connect.to_string(), "login with *** failed");

        let db = redact(
            Error::Db(DbError {
                message: "bad hunter2".to_owned(),
                code: "28P01".to_owned(),
                detail: Some("hunter2 again".to_owned()),
                hint: None,
                position: None,
            }),
            &password,
        );
        assert_eq!(db.to_string(), "bad ***");
    }

    #[tokio::test]
    async fn an_invalid_login_is_rejected_before_any_network_traffic() {
        let params = ConnectionParams::new("bad host", 5432, "u", "p");

        assert!(matches!(connect(&params).await, Err(Error::Invalid(_))));
    }

    #[tokio::test]
    async fn an_unreachable_server_times_out_or_refuses_without_leaking_the_password() {
        let mut params = ConnectionParams::new("127.0.0.1", 1, "u", "hunter2");
        params.connect_timeout = Duration::from_millis(500);

        let error = connect(&params).await.unwrap_err();

        assert!(matches!(error, Error::Connect(_)), "{error:?}");
        assert!(!error.to_string().contains("hunter2"));
    }
}
