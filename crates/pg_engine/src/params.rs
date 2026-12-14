use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::secret::Secret;
use crate::tunnel::Tunnel;

/// How a connection uses TLS. The names are libpq's `sslmode` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SslMode {
    Disable,
    /// Plain first, TLS only if the server refuses plain.
    Allow,
    #[default]
    Prefer,
    /// Encrypted, without checking who the server is (unless a CA is given, which then makes it `VerifyCa`).
    Require,
    /// Encrypted, and the certificate must chain to the CA. The host name is not checked.
    VerifyCa,
    /// Encrypted, the certificate must chain to the CA and match the host name.
    VerifyFull,
}

impl SslMode {
    pub const ALL: [Self; 6] = [
        Self::Disable,
        Self::Allow,
        Self::Prefer,
        Self::Require,
        Self::VerifyCa,
        Self::VerifyFull,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disable => "disable",
            Self::Allow => "allow",
            Self::Prefer => "prefer",
            Self::Require => "require",
            Self::VerifyCa => "verify-ca",
            Self::VerifyFull => "verify-full",
        }
    }
}

impl FromStr for SslMode {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.as_str() == value)
            .ok_or_else(|| Error::Invalid(format!("unknown sslmode `{value}`")))
    }
}

/// TLS settings. Certificates and the key are PEM text, so the engine never touches the filesystem.
#[derive(Debug, Clone, Default)]
pub struct SslOptions {
    pub mode: SslMode,
    /// Trusted CA. Without one, `verify-ca` and `verify-full` trust the public web CAs.
    pub ca_pem: Option<String>,
    /// Client certificate and key, for servers that authenticate by certificate.
    pub client_cert_pem: Option<String>,
    pub client_key_pem: Option<Secret>,
}

/// Settings applied to every session right after it connects.
#[derive(Debug, Clone, Default)]
pub struct SessionOptions {
    /// `default_transaction_read_only = on`. A guard against mistakes: a user can still `SET` it back.
    /// Real protection is a role without write privileges.
    pub read_only: bool,
    pub statement_timeout: Option<Duration>,
    /// A value as `SET search_path TO` takes it, such as `app, public`.
    pub search_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ConnectionParams {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: Secret,
    pub dbname: String,
    /// Whether a person named `dbname`. If not, it is only the first guess, and `ActiveConnection::open` may settle
    /// on another database the login can enter.
    pub database_chosen: bool,
    pub ssl: SslOptions,
    pub connect_timeout: Duration,
    pub application_name: String,
    pub session: SessionOptions,
    /// With a tunnel, `host` and `port` are as the SSH server resolves them. Every copy of these settings shares
    /// the one SSH session.
    pub tunnel: Option<Arc<Tunnel>>,
}

impl ConnectionParams {
    pub const DEFAULT_PORT: u16 = 5432;
    pub const DEFAULT_DATABASE: &'static str = "postgres";

    pub fn new(host: impl Into<String>, port: u16, user: impl Into<String>, password: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            port,
            user: user.into(),
            password: Secret::new(password),
            dbname: Self::DEFAULT_DATABASE.to_owned(),
            database_chosen: false,
            ssl: SslOptions::default(),
            connect_timeout: Duration::from_secs(5),
            application_name: "PostgreAdmin".to_owned(),
            session: SessionOptions::default(),
            tunnel: None,
        }
    }

    /// Uses the database a person typed. Left blank, the login falls back to the first one it can enter.
    pub fn choose_database(&mut self, name: &str) {
        let name = name.trim();

        if !name.is_empty() {
            name.clone_into(&mut self.dbname);
            self.database_chosen = true;
        }
    }

    /// The databases to try, in order. A chosen one is the only candidate; otherwise the usual maintenance
    /// databases and the one libpq would pick (named like the user).
    pub fn database_candidates(&self) -> Vec<String> {
        if self.database_chosen {
            return vec![self.dbname.clone()];
        }

        let mut candidates: Vec<String> = Vec::new();

        for name in [Self::DEFAULT_DATABASE, "template1", self.user.as_str()] {
            if !name.is_empty() && !candidates.iter().any(|known| known == name) {
                candidates.push(name.to_owned());
            }
        }

        candidates
    }

    /// The same login, on another database of the server.
    pub fn with_database(&self, dbname: &str) -> Self {
        Self {
            dbname: dbname.to_owned(),
            database_chosen: true,
            ..self.clone()
        }
    }

    /// Rejects values that can't be a real login, before any network traffic.
    pub fn validate(&self) -> Result<()> {
        let invalid = |message: &str| Err(Error::Invalid(message.to_owned()));

        if self.host.is_empty() || self.host.len() > 253 {
            return invalid("the host must be between 1 and 253 characters");
        }

        if !host_is_valid(&self.host) {
            return invalid("the host has characters a host name can't have");
        }

        if self.port == 0 {
            return invalid("the port must be between 1 and 65535");
        }

        for (label, value) in [
            ("user", &self.user),
            ("database", &self.dbname),
            ("application name", &self.application_name),
        ] {
            if value.is_empty() || value.len() > 63 || value.contains('\0') {
                return Err(Error::Invalid(format!(
                    "the {label} must be between 1 and 63 bytes and have no NUL"
                )));
            }
        }

        if self.password.expose().contains('\0') {
            return invalid("the password can't contain a NUL byte");
        }

        Ok(())
    }
}

/// Whether `host` can be a host name or an address, with nothing that would read as other syntax.
pub(crate) fn host_is_valid(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, ',' | '/' | '\\' | '@'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> ConnectionParams {
        ConnectionParams::new("db.example.com", 5432, "postgres", "secret")
    }

    #[test]
    fn sslmode_round_trips_through_its_name() {
        for mode in SslMode::ALL {
            assert_eq!(mode.as_str().parse::<SslMode>().unwrap(), mode);
        }

        assert!("verify_full".parse::<SslMode>().is_err());
    }

    #[test]
    fn sslmode_uses_kebab_case_in_json() {
        assert_eq!(serde_json::to_string(&SslMode::VerifyFull).unwrap(), "\"verify-full\"");
        assert_eq!(
            serde_json::from_str::<SslMode>("\"verify-ca\"").unwrap(),
            SslMode::VerifyCa
        );
    }

    #[test]
    fn a_normal_login_is_valid() {
        assert!(params().validate().is_ok());
        assert!(ConnectionParams::new("::1", 5432, "u", "").validate().is_ok());
        assert!(ConnectionParams::new("192.168.1.10", 5433, "u", "").validate().is_ok());
    }

    #[test]
    fn hosts_that_could_smuggle_other_syntax_are_rejected() {
        for host in ["", "a b", "a,b", "/var/run/postgresql", "user@host", "h\nost", "a\\b"] {
            assert!(
                ConnectionParams::new(host, 5432, "u", "p").validate().is_err(),
                "{host:?}"
            );
        }
    }

    #[test]
    fn port_user_and_database_are_checked() {
        assert!(ConnectionParams::new("h", 0, "u", "p").validate().is_err());
        assert!(ConnectionParams::new("h", 5432, "", "p").validate().is_err());
        assert!(
            ConnectionParams::new("h", 5432, "x".repeat(64), "p")
                .validate()
                .is_err()
        );
        assert!(params().with_database("").validate().is_err());
        assert!(ConnectionParams::new("h", 5432, "u", "a\0b").validate().is_err());
    }

    #[test]
    fn debug_output_never_shows_the_password() {
        assert!(!format!("{:?}", params()).contains("secret"));
    }

    #[test]
    fn without_a_chosen_database_it_tries_the_usual_ones_once_each() {
        let mut login = ConnectionParams::new("h", 5432, "app_user", "p");

        assert!(!login.database_chosen);
        assert_eq!(login.database_candidates(), ["postgres", "template1", "app_user"]);

        // A user named like a candidate doesn't repeat it.
        assert_eq!(
            ConnectionParams::new("h", 5432, "postgres", "p").database_candidates(),
            ["postgres", "template1"]
        );

        // A blank choice is no choice; a typed one is the only candidate.
        login.choose_database("   ");
        assert!(!login.database_chosen);

        login.choose_database(" shop ");
        assert!(login.database_chosen);
        assert_eq!(login.database_candidates(), ["shop"]);
    }

    #[test]
    fn with_database_keeps_everything_else() {
        let other = params().with_database("shop");

        assert_eq!(other.dbname, "shop");
        assert_eq!(other.host, "db.example.com");
        assert_eq!(other.password, Secret::new("secret"));
    }
}
