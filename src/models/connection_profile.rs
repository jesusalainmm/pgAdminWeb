use std::time::Duration;

use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::time::Timestamp;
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
    pub last_version: Option<String>,
    pub last_connected_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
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
        }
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
    pub last_version: Option<String>,
    pub last_connected_at: Option<String>,
}
