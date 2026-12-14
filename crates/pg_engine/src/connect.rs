use std::error::Error as _;
use std::fmt;
use std::io;
use std::net::IpAddr;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio_postgres::config::SslMode as PgSslMode;
use tokio_postgres::tls::{MakeTlsConnect, TlsConnect};
use tokio_postgres::{AsyncMessage, CancelToken, Config, Connection, NoTls, Socket};
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::error::{Error, Result};
use crate::params::{ConnectionParams, SessionOptions, SslMode};
use crate::secret::Secret;
use crate::tls;
use crate::tunnel::{SshStream, Tunnel};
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
    via: Option<Via>,
    info: Arc<ServerInfo>,
}

/// The way to the server of a connection that goes through SSH, which cancelling has to take too.
#[derive(Clone)]
struct Via {
    tunnel: Arc<Tunnel>,
    host: String,
    port: u16,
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
            via: self.via.clone(),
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
    via: Option<Via>,
}

impl Canceller {
    pub async fn cancel(&self) -> Result<()> {
        let Some(via) = &self.via else {
            return match &self.tls {
                Some(tls) => self.token.cancel_query(tls.clone()).await,
                None => self.token.cancel_query(NoTls).await,
            }
            .map_err(Error::from);
        };
        let stream = via.tunnel.stream(&via.host, via.port).await?;

        match &self.tls {
            Some(tls) => {
                let tls = over_tls(&mut tls.clone(), &via.host);

                self.token.cancel_query_raw(stream, tls).await
            }
            None => self.token.cancel_query_raw(stream, NoTls).await,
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

    let tls = (mode != SslMode::Disable)
        .then(|| tls::connector(&params.ssl))
        .transpose()?;
    let inner = match (&params.tunnel, &tls) {
        (None, None) => open(&config, NoTls, params, notices).await?,
        (None, Some(tls)) => open(&config, tls.clone(), params, notices).await?,
        (Some(tunnel), None) => open_through(tunnel, &config, NoTls, params, notices).await?,
        (Some(tunnel), Some(tls)) => {
            let stream_tls = over_tls(&mut tls.clone(), &params.host);

            open_through(tunnel, &config, stream_tls, params, notices).await?
        }
    };

    let info = server_info(&inner).await?;
    apply_session_options(&inner, &params.session).await?;

    Ok(Client {
        inner,
        tls,
        via: params.tunnel.as_ref().map(|tunnel| Via {
            tunnel: Arc::clone(tunnel),
            host: params.host.clone(),
            port: params.port,
        }),
        info: Arc::new(info),
    })
}

/// The TLS of a connection over a stream of our own. The certificate is checked against the server's name, not
/// against whatever carries the bytes.
fn over_tls(tls: &mut MakeRustlsConnect, host: &str) -> <MakeRustlsConnect as MakeTlsConnect<SshStream>>::TlsConnect {
    // It can't fail: a name TLS doesn't accept is reported when connecting.
    let Ok(connector) = <MakeRustlsConnect as MakeTlsConnect<SshStream>>::make_tls_connect(tls, host);

    connector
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
    T: MakeTlsConnect<Socket> + Clone + Send + 'static,
    T::Stream: Send + 'static,
{
    // The config's connect_timeout covers the TCP connection only; this one covers the name, TLS and login too...
    let connecting = tokio::time::timeout(params.connect_timeout, async {
        let addresses: Vec<IpAddr> = tokio::net::lookup_host((params.host.as_str(), params.port))
            .await
            .map_err(|error| Error::Connect(format!("error connecting to server: {error}")))?
            .map(|address| address.ip())
            .collect();

        open_at(&addresses, config, tls).await
    });

    let (client, connection) = match connecting.await {
        Ok(result) => result?,
        Err(_) => return Err(timed_out(params)),
    };

    drive(connection, notices);

    Ok(client)
}

/// Tries the addresses a name has, one at a time. Left to itself the driver reports whatever the last one said, so
/// a wrong password on `127.0.0.1` would read as "network unreachable" from an `::1` that leads nowhere.
async fn open_at<T>(
    addresses: &[IpAddr],
    config: &Config,
    tls: T,
) -> Result<(tokio_postgres::Client, Connection<Socket, T::Stream>)>
where
    T: MakeTlsConnect<Socket> + Clone,
{
    let mut failed: Option<tokio_postgres::Error> = None;

    for &address in addresses {
        // The certificate is still checked against the name in `host`.
        let mut config = config.clone();
        config.hostaddr(address);

        match config.connect(tls.clone()).await {
            Ok(connected) => return Ok(connected),
            // The server was reached and said no: as libpq does, the other addresses are left alone.
            Err(error) if error.as_db_error().is_some() => return Err(error.into()),
            Err(error) => {
                if failed
                    .as_ref()
                    .is_none_or(|kept| never_reached(kept) && !never_reached(&error))
                {
                    failed = Some(error);
                }
            }
        }
    }

    Err(failed.map_or_else(|| Error::Connect("the host has no address".to_owned()), Error::from))
}

/// Whether the address couldn't even be reached, as opposed to something there failing.
fn never_reached(error: &tokio_postgres::Error) -> bool {
    use io::ErrorKind::{
        AddrNotAvailable, ConnectionRefused, HostUnreachable, NetworkDown, NetworkUnreachable, TimedOut,
    };

    error
        .source()
        .and_then(|source| source.downcast_ref::<io::Error>())
        .is_some_and(|io| {
            matches!(
                io.kind(),
                ConnectionRefused | HostUnreachable | NetworkUnreachable | NetworkDown | AddrNotAvailable | TimedOut
            )
        })
}

/// `open` over a channel of the SSH tunnel, which has its own time limit for reaching the SSH server.
async fn open_through<T>(
    tunnel: &Tunnel,
    config: &Config,
    tls: T,
    params: &ConnectionParams,
    notices: Option<UnboundedSender<Notice>>,
) -> Result<tokio_postgres::Client>
where
    T: TlsConnect<SshStream>,
    T::Stream: Send + 'static,
{
    let stream = tunnel.stream(&params.host, params.port).await?;
    let (client, connection) = match tokio::time::timeout(params.connect_timeout, config.connect_raw(stream, tls)).await
    {
        Ok(result) => result?,
        Err(_) => return Err(timed_out(params)),
    };

    drive(connection, notices);

    Ok(client)
}

/// Runs the half of the connection that talks to the server, until it closes.
fn drive<S, T>(mut connection: Connection<S, T>, notices: Option<UnboundedSender<Notice>>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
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

    /// A server that refuses every login, the way PostgreSQL says it.
    async fn refusing_server() -> u16 {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let mut startup = [0; 512];
                let _ = client.read(&mut startup).await;
                let fields = b"SFATAL\0VFATAL\0C28P01\0Mpassword authentication failed\0\0";
                let length = u32::try_from(fields.len() + 4).unwrap().to_be_bytes();
                let _ = client.write_all(&[b"E".as_slice(), &length, fields].concat()).await;
            }
        });

        port
    }

    #[tokio::test]
    async fn the_refusal_of_one_address_is_not_hidden_by_another_that_leads_nowhere() {
        let port = refusing_server().await;
        let listening: IpAddr = "127.0.0.1".parse().unwrap();
        let silent: IpAddr = "::1".parse().unwrap();

        for addresses in [[listening, silent], [silent, listening]] {
            let mut config = Config::new();
            config.host("db.example.com").port(port).user("u").password("p");

            let error = open_at(&addresses, &config, NoTls).await.err().unwrap();

            assert!(
                matches!(&error, Error::Db(db) if db.code == "28P01"),
                "{addresses:?}: {error:?}"
            );
        }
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
