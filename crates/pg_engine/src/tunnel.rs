//! SSH tunnels: a PostgreSQL server reached through another machine.
//!
//! Every database connection travels in a `direct-tcpip` channel of its own over one SSH session and is handed
//! straight to the driver, so no local port is open for other programs of this machine to use. `pg_dump` is a
//! program of its own and can only dial TCP: `Tunnel::forward` gives it a port while it needs one.

use std::fmt;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use russh::client::{self, Handle, Msg};
use russh::keys::{HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate, decode_secret_key};
use russh::{ChannelOpenFailure, ChannelStream};
use serde::Serialize;
use tokio::io::copy_bidirectional;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use crate::error::{Error, Result};
use crate::params::host_is_valid;
use crate::secret::Secret;

/// What a database connection runs over at this end of the tunnel.
pub type SshStream = ChannelStream<Msg>;

/// Keeps the session through routers that drop quiet ones, and notices when the other end is gone.
const KEEPALIVE: Duration = Duration::from_secs(30);
const PING_WAIT: Duration = Duration::from_secs(5);
/// Longer than any real private key, so that a pasted file of another kind fails early.
const MAX_KEY: usize = 16 * 1024;

#[derive(Debug, Clone)]
pub enum SshAuth {
    Password(Secret),
    /// A key in OpenSSH, PEM or PuTTY form.
    PrivateKey {
        key: Secret,
        passphrase: Option<Secret>,
    },
}

#[derive(Debug, Clone)]
pub struct SshOptions {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub auth: SshAuth,
    /// `SHA256:…` of the key the server has to present. No other is accepted.
    pub host_key: String,
    pub connect_timeout: Duration,
}

/// The key a server identifies itself with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HostKey {
    /// Such as `ssh-ed25519`.
    pub algorithm: String,
    /// `SHA256:…`, as `ssh-keygen -lf` prints it.
    pub fingerprint: String,
}

/// Why a tunnel couldn't be used. None of these carries a password or a key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SshError {
    #[error("SSH: can't reach the server: {0}")]
    Unreachable(String),
    #[error("SSH: the server shows another key ({} {})", .0.algorithm, .0.fingerprint)]
    HostKeyChanged(HostKey),
    #[error("SSH: the server rejected the login")]
    Rejected,
    #[error("SSH: the private key can't be read: {0}")]
    UnreadableKey(String),
    #[error("SSH: the server doesn't allow forwarding to that address")]
    ForwardingDenied,
    #[error("SSH: the server can't reach {host}:{port}")]
    TargetUnreachable { host: String, port: u16 },
}

/// Accepts the server only if it presents the expected key, and notes which one it did present.
struct Verifier {
    /// `None` only to read the key, which then is never accepted.
    expected: Option<String>,
    shown: Arc<Mutex<Option<HostKey>>>,
}

impl client::Handler for Verifier {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> std::result::Result<bool, russh::Error> {
        // A certificate is pinned by the key it certifies: that is the one the server proves it holds.
        let data = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.key_data(),
            PublicKeyOrCertificate::Certificate(certificate) => certificate.public_key(),
        };
        let shown = HostKey {
            algorithm: data.algorithm().to_string(),
            fingerprint: data.fingerprint(HashAlg::Sha256).to_string(),
        };
        let trusted = self.expected.as_ref() == Some(&shown.fingerprint);

        *lock(&self.shown) = Some(shown);

        Ok(trusted)
    }
}

/// One SSH session, opened when first needed and again if it drops.
pub struct Tunnel {
    options: SshOptions,
    session: tokio::sync::Mutex<Option<Arc<Handle<Verifier>>>>,
}

impl fmt::Debug for Tunnel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Tunnel")
            .field("host", &self.options.host)
            .field("port", &self.options.port)
            .field("user", &self.options.user)
            .finish_non_exhaustive()
    }
}

impl Tunnel {
    /// Checks the settings without touching the network.
    pub fn new(options: SshOptions) -> Result<Self> {
        let invalid = |message: &str| Err(Error::Invalid(message.to_owned()));

        check_address(&options.host, options.port)?;

        if options.user.is_empty() || options.user.len() > 128 || options.user.chars().any(char::is_control) {
            return invalid("the SSH user must be between 1 and 128 bytes");
        }

        if !is_fingerprint(&options.host_key) {
            return invalid("the SSH server's fingerprint must look like SHA256: and 43 characters");
        }

        match &options.auth {
            SshAuth::Password(password) if password.expose().is_empty() => {
                return invalid("the SSH password is missing");
            }
            SshAuth::PrivateKey { key, .. } if key.expose().is_empty() || key.expose().len() > MAX_KEY => {
                return invalid("the SSH private key is missing or too long");
            }
            _ => {}
        }

        Ok(Self {
            options,
            session: tokio::sync::Mutex::new(None),
        })
    }

    /// The host the tunnel goes through.
    pub fn host(&self) -> &str {
        &self.options.host
    }

    /// A connection from the SSH server to `host:port`, as that server resolves the name.
    pub async fn stream(&self, host: &str, port: u16) -> Result<SshStream> {
        let mut stale = None;

        loop {
            let session = self.session(stale.as_ref()).await?;
            let opening = session.channel_open_direct_tcpip(host, u32::from(port), "127.0.0.1", 0);
            let failure = match timeout(self.options.connect_timeout, opening).await {
                Ok(Ok(channel)) => return Ok(channel.into_stream()),
                // The session works: it is the destination that was refused, and asking again changes nothing.
                Ok(Err(russh::Error::ChannelOpenFailure(reason))) => return Err(refused(reason, host, port).into()),
                Ok(Err(error)) => error.to_string(),
                // A session that still answers means the wait is for the destination, not for SSH.
                Err(_) if answers(&session).await => {
                    return Err(SshError::TargetUnreachable {
                        host: host.to_owned(),
                        port,
                    }
                    .into());
                }
                Err(_) => "timed out".to_owned(),
            };

            // A session kept from earlier may have died without a word: one more try, on a new one.
            if stale.is_some() {
                return Err(SshError::Unreachable(failure).into());
            }

            stale = Some(session);
        }
    }

    /// A port of this machine that leads to `host:port` through the tunnel, for as long as the value lives. What
    /// connected while it did stays connected.
    pub async fn forward(self: &Arc<Self>, host: &str, port: u16) -> Result<Forward> {
        // Logging in first reports what is wrong with the tunnel before any program is started.
        self.session(None).await?;

        let unavailable = |error: std::io::Error| Error::Connect(format!("can't open a local port: {error}"));
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.map_err(unavailable)?;
        let local = listener.local_addr().map_err(unavailable)?.port();
        let tunnel = Arc::clone(self);
        let host = host.to_owned();
        let task = tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let tunnel = Arc::clone(&tunnel);
                let host = host.clone();

                tokio::spawn(async move {
                    match tunnel.stream(&host, port).await {
                        Ok(mut stream) => {
                            copy_bidirectional(&mut socket, &mut stream).await.ok();
                        }
                        Err(error) => tracing::warn!(%error, "can't forward a connection through SSH"),
                    }
                });
            }
        });

        Ok(Forward { port: local, task })
    }

    /// The session in use, or a new one. `stale` is one that turned out not to work any more.
    async fn session(&self, stale: Option<&Arc<Handle<Verifier>>>) -> Result<Arc<Handle<Verifier>>> {
        // Held while logging in, so that connections arriving together share the one session.
        let mut current = self.session.lock().await;

        if let Some(session) = current.as_ref()
            && !session.is_closed()
            && !stale.is_some_and(|stale| Arc::ptr_eq(stale, session))
        {
            return Ok(Arc::clone(session));
        }

        *current = None;

        let session = timeout(self.options.connect_timeout, self.log_in())
            .await
            .map_err(|_| SshError::Unreachable("timed out".to_owned()))??;
        let session = Arc::new(session);

        *current = Some(Arc::clone(&session));

        Ok(session)
    }

    async fn log_in(&self) -> Result<Handle<Verifier>> {
        let options = &self.options;
        let key = match &options.auth {
            SshAuth::Password(_) => None,
            SshAuth::PrivateKey { key, passphrase } => Some(decode(key.clone(), passphrase.clone()).await?),
        };
        let shown = Arc::new(Mutex::new(None));
        let verifier = Verifier {
            expected: Some(options.host_key.clone()),
            shown: Arc::clone(&shown),
        };

        let mut session = client::connect(config(), (options.host.as_str(), options.port), verifier)
            .await
            .map_err(|error| match lock(&shown).take() {
                Some(key) if key.fingerprint != options.host_key => SshError::HostKeyChanged(key),
                _ => SshError::Unreachable(error.to_string()),
            })?;

        let lost = |error: russh::Error| SshError::Unreachable(error.to_string());
        let outcome = match (&options.auth, key) {
            (SshAuth::Password(password), _) => {
                session
                    .authenticate_password(options.user.as_str(), password.expose())
                    .await
            }
            (SshAuth::PrivateKey { .. }, Some(key)) => {
                // Only RSA keys have a hash to choose. A server that doesn't say which it takes gets SHA-256:
                // the SHA-1 of old is refused by current ones.
                let hash = session.best_supported_rsa_hash().await.map_err(lost)?;
                let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash.unwrap_or(Some(HashAlg::Sha256)));

                session.authenticate_publickey(options.user.as_str(), key).await
            }
            (SshAuth::PrivateKey { .. }, None) => return Err(SshError::Rejected.into()),
        };

        if !outcome.map_err(lost)?.success() {
            return Err(SshError::Rejected.into());
        }

        Ok(session)
    }
}

/// A local port that leads through a tunnel. Dropping it stops listening.
pub struct Forward {
    port: u16,
    task: JoinHandle<()>,
}

impl Forward {
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Forward {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The key the server at `host:port` presents, without logging in. It proves nothing by itself: whoever is going
/// to trust it has to compare it with the one the server's administrator gives.
pub async fn host_key(host: &str, port: u16, limit: Duration) -> Result<HostKey> {
    check_address(host, port)?;

    let shown = Arc::new(Mutex::new(None));
    let verifier = Verifier {
        expected: None,
        shown: Arc::clone(&shown),
    };
    // With no key expected the handshake always fails, right after the server has shown its own.
    let outcome = timeout(limit, client::connect(config(), (host, port), verifier)).await;
    let key = lock(&shown).take();

    key.ok_or_else(|| {
        let reason = match outcome {
            Ok(Err(error)) => error.to_string(),
            Ok(Ok(_)) => "the server showed no key".to_owned(),
            Err(_) => "timed out".to_owned(),
        };

        SshError::Unreachable(reason).into()
    })
}

fn config() -> Arc<client::Config> {
    Arc::new(client::Config {
        keepalive_interval: Some(KEEPALIVE),
        nodelay: true,
        ..client::Config::default()
    })
}

async fn answers(session: &Handle<Verifier>) -> bool {
    // The ping also "succeeds" when the session ends while waiting for the reply, hence the second look.
    timeout(PING_WAIT, session.send_ping())
        .await
        .is_ok_and(|sent| sent.is_ok())
        && !session.is_closed()
}

/// Encrypted keys are slow to open on purpose, so it happens off the threads that serve requests.
async fn decode(key: Secret, passphrase: Option<Secret>) -> Result<PrivateKey> {
    tokio::task::spawn_blocking(move || decode_secret_key(key.expose(), passphrase.as_ref().map(Secret::expose)))
        .await
        .map_err(|error| SshError::UnreadableKey(error.to_string()))?
        .map_err(|error| SshError::UnreadableKey(error.to_string()).into())
}

fn refused(reason: ChannelOpenFailure, host: &str, port: u16) -> SshError {
    match reason {
        ChannelOpenFailure::AdministrativelyProhibited => SshError::ForwardingDenied,
        _ => SshError::TargetUnreachable {
            host: host.to_owned(),
            port,
        },
    }
}

fn check_address(host: &str, port: u16) -> Result<()> {
    if !host_is_valid(host) {
        return Err(Error::Invalid("the SSH host isn't a host name or address".to_owned()));
    }

    if port == 0 {
        return Err(Error::Invalid("the SSH port must be between 1 and 65535".to_owned()));
    }

    Ok(())
}

/// `SHA256:` and the 32 bytes of the hash in base64 without padding.
fn is_fingerprint(value: &str) -> bool {
    value.strip_prefix("SHA256:").is_some_and(|hash| {
        hash.len() == 43
            && hash
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'+' || byte == b'/')
    })
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> SshOptions {
        SshOptions {
            host: "bastion.example.com".to_owned(),
            port: 22,
            user: "tunnel".to_owned(),
            auth: SshAuth::Password(Secret::new("hunter2")),
            host_key: format!("SHA256:{}", "a".repeat(43)),
            connect_timeout: Duration::from_millis(300),
        }
    }

    #[test]
    fn settings_are_checked_before_any_network_traffic() {
        assert!(Tunnel::new(options()).is_ok());

        let wrong: [fn(&mut SshOptions); 7] = [
            |options| options.host = "user@host".to_owned(),
            |options| options.port = 0,
            |options| options.user = String::new(),
            |options| options.host_key = String::new(),
            |options| options.host_key = "MD5:aa:bb".to_owned(),
            |options| options.auth = SshAuth::Password(Secret::new("")),
            |options| {
                options.auth = SshAuth::PrivateKey {
                    key: Secret::new("x".repeat(MAX_KEY + 1)),
                    passphrase: None,
                };
            },
        ];

        for spoil in wrong {
            let mut options = options();

            spoil(&mut options);
            assert!(matches!(Tunnel::new(options), Err(Error::Invalid(_))));
        }
    }

    #[test]
    fn debug_output_never_shows_the_password() {
        assert!(!format!("{:?}", Tunnel::new(options()).unwrap()).contains("hunter2"));
        assert!(!format!("{:?}", options()).contains("hunter2"));
    }

    #[tokio::test]
    async fn an_unreachable_server_says_so() {
        let mut options = options();

        options.host = "127.0.0.1".to_owned();
        options.port = 1;

        let error = Tunnel::new(options).unwrap().stream("127.0.0.1", 5432).await.err();

        assert!(matches!(error, Some(Error::Ssh(SshError::Unreachable(_)))), "{error:?}");
        assert!(matches!(
            host_key("127.0.0.1", 1, Duration::from_millis(300)).await,
            Err(Error::Ssh(SshError::Unreachable(_)))
        ));
    }

    #[tokio::test]
    async fn a_key_that_cant_be_read_is_told_apart_from_a_refused_login() {
        let mut options = options();

        options.auth = SshAuth::PrivateKey {
            key: Secret::new("not a key"),
            passphrase: None,
        };

        let error = Tunnel::new(options).unwrap().stream("127.0.0.1", 5432).await.err();

        assert!(
            matches!(error, Some(Error::Ssh(SshError::UnreadableKey(_)))),
            "{error:?}"
        );
    }
}
