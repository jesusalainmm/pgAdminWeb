use std::sync::Arc;
use std::time::Duration;

use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::time::Timestamp;
use pg_engine::tunnel::{SshAuth, SshOptions, Tunnel};
use pg_engine::{ConnectionParams, Secret, SessionOptions, SslMode, SslOptions};
use serde::Serialize;

#[model]
pub struct ConnectionProfile {
    pub id: i64,
    pub account_id: i64,
    pub name: String,
    pub folder: Option<String>,
    pub color: Option<String>,
    pub host: String,
    pub port: i32,
    pub username: String,
    #[serde(skip)]
    pub password: Option<Encrypted<String>>,
    pub dbname: String,
    pub ssl_mode: String,
    pub ssl_ca: Option<String>,
    pub ssl_cert: Option<String>,
    #[serde(skip)]
    pub ssl_key: Option<Encrypted<String>>,
    pub connect_timeout: i32,
    pub application_name: Option<String>,
    pub search_path: Option<String>,
    pub statement_timeout_ms: Option<i32>,
    pub read_only: bool,
    pub ssh_host: Option<String>,
    pub ssh_port: i32,
    pub ssh_user: Option<String>,
    pub ssh_auth: String,
    #[serde(skip)]
    pub ssh_password: Option<Encrypted<String>>,
    #[serde(skip)]
    pub ssh_key: Option<Encrypted<String>>,
    #[serde(skip)]
    pub ssh_key_passphrase: Option<Encrypted<String>>,
    pub ssh_host_key: Option<String>,
    pub last_version: Option<String>,
    pub last_connected_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The SSH server a connection goes through, and how to log in to it.
pub struct SshSpec {
    pub host: String,
    pub port: i32,
    pub user: String,
    /// `password` or `key`, and only the secrets of that one are set.
    pub auth: String,
    pub password: Option<String>,
    pub key: Option<String>,
    pub passphrase: Option<String>,
    pub host_key: String,
}

impl SshSpec {
    /// Checks the settings without touching the network. The error is a message for the person filling in the form.
    pub fn tunnel(&self, connect_timeout: Duration) -> Result<Tunnel, String> {
        if self.host_key.is_empty() {
            return Err("Lee la huella del servidor SSH y confirma que es la suya.".to_owned());
        }

        let port = u16::try_from(self.port).map_err(|_| "El puerto SSH no es válido.".to_owned())?;
        let auth = match self.auth.as_str() {
            "password" => SshAuth::Password(Secret::new(
                self.password
                    .as_deref()
                    .ok_or_else(|| "Falta la contraseña SSH de esta conexión.".to_owned())?,
            )),
            "key" => SshAuth::PrivateKey {
                key: Secret::new(
                    self.key
                        .as_deref()
                        .ok_or_else(|| "Falta la clave privada SSH de esta conexión.".to_owned())?,
                ),
                passphrase: self.passphrase.as_deref().map(Secret::new),
            },
            _ => return Err("La forma de identificarse por SSH no es válida.".to_owned()),
        };

        Tunnel::new(SshOptions {
            host: self.host.clone(),
            port,
            user: self.user.clone(),
            auth,
            host_key: self.host_key.clone(),
            connect_timeout,
        })
        .map_err(|_| "Revisa el servidor, el usuario y la huella del túnel SSH.".to_owned())
    }
}

/// Everything needed to connect, without being a saved row, so a form can be tested before it is saved.
pub struct ConnectionSpec {
    pub host: String,
    pub port: i32,
    pub username: String,
    pub password: Option<String>,
    pub dbname: String,
    pub ssl_mode: String,
    pub ssl_ca: Option<String>,
    pub ssl_cert: Option<String>,
    pub ssl_key: Option<String>,
    pub connect_timeout: i32,
    pub application_name: Option<String>,
    pub search_path: Option<String>,
    pub statement_timeout_ms: Option<i32>,
    pub read_only: bool,
    /// `None` connects directly over TCP/IP.
    pub ssh: Option<SshSpec>,
}

impl ConnectionSpec {
    /// The error is a message for the person filling in the form.
    pub fn params(&self) -> Result<ConnectionParams, String> {
        let port = u16::try_from(self.port).map_err(|_| "El puerto no es válido.".to_owned())?;
        let password = self
            .password
            .as_deref()
            .ok_or_else(|| "Falta la contraseña de esta conexión.".to_owned())?;
        let mode: SslMode = self
            .ssl_mode
            .parse()
            .map_err(|_| "El modo SSL no es válido.".to_owned())?;

        if self.ssl_cert.is_some() != self.ssl_key.is_some() {
            return Err("El certificado de cliente y su clave van juntos.".to_owned());
        }

        let mut params = ConnectionParams::new(&self.host, port, &self.username, password);

        params.choose_database(&self.dbname);
        params.ssl = SslOptions {
            mode,
            ca_pem: self.ssl_ca.clone(),
            client_cert_pem: self.ssl_cert.clone(),
            client_key_pem: self.ssl_key.as_deref().map(Secret::new),
        };
        params.connect_timeout = Duration::from_secs(u64::try_from(self.connect_timeout).unwrap_or(5).clamp(1, 60));
        params.session = SessionOptions {
            read_only: self.read_only,
            statement_timeout: self
                .statement_timeout_ms
                .and_then(|ms| u64::try_from(ms).ok())
                .filter(|ms| *ms > 0)
                .map(Duration::from_millis),
            search_path: self.search_path.clone(),
        };

        if let Some(name) = &self.application_name {
            params.application_name.clone_from(name);
        }

        if let Some(ssh) = &self.ssh {
            params.tunnel = Some(Arc::new(ssh.tunnel(params.connect_timeout)?));
        }

        Ok(params)
    }
}

impl ConnectionProfile {
    /// `password` is what the user typed when the profile doesn't keep one.
    pub fn spec(&self, password: Option<&str>) -> ConnectionSpec {
        ConnectionSpec {
            host: self.host.clone(),
            port: self.port,
            username: self.username.clone(),
            password: password
                .map(str::to_owned)
                .or_else(|| self.password.as_deref().cloned()),
            dbname: self.dbname.clone(),
            ssl_mode: self.ssl_mode.clone(),
            ssl_ca: self.ssl_ca.clone(),
            ssl_cert: self.ssl_cert.clone(),
            ssl_key: self.ssl_key.as_deref().cloned(),
            connect_timeout: self.connect_timeout,
            application_name: self.application_name.clone(),
            search_path: self.search_path.clone(),
            statement_timeout_ms: self.statement_timeout_ms,
            read_only: self.read_only,
            ssh: self.ssh(),
        }
    }

    pub fn ssh(&self) -> Option<SshSpec> {
        Some(SshSpec {
            host: self.ssh_host.clone()?,
            port: self.ssh_port,
            user: self.ssh_user.clone().unwrap_or_default(),
            auth: self.ssh_auth.clone(),
            password: self.ssh_password.as_deref().cloned(),
            key: self.ssh_key.as_deref().cloned(),
            passphrase: self.ssh_key_passphrase.as_deref().cloned(),
            host_key: self.ssh_host_key.clone().unwrap_or_default(),
        })
    }

    pub fn params(&self, password: Option<&str>) -> Result<ConnectionParams, String> {
        self.spec(password).params()
    }

    pub fn summary(&self) -> ProfileSummary {
        ProfileSummary {
            id: self.id,
            name: self.name.clone(),
            folder: self.folder.clone(),
            color: self.color.clone(),
            host: self.host.clone(),
            port: self.port,
            username: self.username.clone(),
            dbname: self.dbname.clone(),
            ssl_mode: self.ssl_mode.clone(),
            ssl_ca: self.ssl_ca.clone(),
            ssl_cert: self.ssl_cert.clone(),
            has_password: self.password.is_some(),
            has_ssl_key: self.ssl_key.is_some(),
            connect_timeout: self.connect_timeout,
            application_name: self.application_name.clone(),
            search_path: self.search_path.clone(),
            statement_timeout_ms: self.statement_timeout_ms,
            read_only: self.read_only,
            ssh_host: self.ssh_host.clone(),
            ssh_port: self.ssh_port,
            ssh_user: self.ssh_user.clone(),
            ssh_auth: self.ssh_auth.clone(),
            ssh_host_key: self.ssh_host_key.clone(),
            has_ssh_password: self.ssh_password.is_some(),
            has_ssh_key: self.ssh_key.is_some(),
            last_version: self.last_version.clone(),
            last_connected_at: self.last_connected_at.map(|at| at.to_string()),
        }
    }
}

/// What the connections page may know about a profile: everything except the secrets.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummary {
    pub id: i64,
    pub name: String,
    pub folder: Option<String>,
    pub color: Option<String>,
    pub host: String,
    pub port: i32,
    pub username: String,
    pub dbname: String,
    pub ssl_mode: String,
    pub ssl_ca: Option<String>,
    pub ssl_cert: Option<String>,
    pub has_password: bool,
    pub has_ssl_key: bool,
    pub connect_timeout: i32,
    pub application_name: Option<String>,
    pub search_path: Option<String>,
    pub statement_timeout_ms: Option<i32>,
    pub read_only: bool,
    pub ssh_host: Option<String>,
    pub ssh_port: i32,
    pub ssh_user: Option<String>,
    pub ssh_auth: String,
    pub ssh_host_key: Option<String>,
    pub has_ssh_password: bool,
    pub has_ssh_key: bool,
    pub last_version: Option<String>,
    pub last_connected_at: Option<String>,
}
