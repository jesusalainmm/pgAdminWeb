use std::time::Duration;

use laravel::config::Section;
use laravel::http::{IntoResponse, Response};
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{InvalidInput, invalid};

use crate::config::pgweb::Pgweb;
use crate::connections::{self, Connections, Target};
use crate::http::middleware;
use crate::models::{ConnectionProfile, ConnectionSpec, SshSpec};

#[laravel::input(fills = ConnectionProfile)]
#[validate(anyone)]
pub struct ProfileForm {
    /// The profile being edited, sent only when testing a form so blank secrets reuse the saved ones.
    #[fill(skip)]
    pub id: Option<i64>,
    #[validate(required, max_length(80), label = "nombre")]
    pub name: String,
    #[validate(max_length(80), label = "carpeta")]
    pub folder: Option<String>,
    #[validate(hex_color, label = "color")]
    pub color: Option<String>,
    #[validate(required, max_length(253), label = "host")]
    pub host: String,
    #[validate(required, min_value(1), max_value(65535), label = "puerto")]
    pub port: i32,
    #[validate(required, max_length(63), label = "usuario")]
    pub username: String,
    #[fill(skip)]
    pub password: Option<String>,
    /// Keeps no password, so it is asked for each time the profile is opened.
    #[fill(skip)]
    #[serde(default)]
    pub clear_password: bool,
    /// Optional: left blank, the connection uses the first database the login can enter.
    #[fill(skip)]
    #[validate(max_length(63), label = "base de datos")]
    pub dbname: Option<String>,
    #[validate(
        required,
        one_of("disable", "allow", "prefer", "require", "verify-ca", "verify-full"),
        label = "modo SSL"
    )]
    pub ssl_mode: String,
    #[validate(max_length(20000), label = "certificado de la CA")]
    pub ssl_ca: Option<String>,
    #[validate(max_length(20000), label = "certificado de cliente")]
    pub ssl_cert: Option<String>,
    #[fill(skip)]
    #[validate(max_length(20000), label = "clave de cliente")]
    pub ssl_key: Option<String>,
    #[fill(skip)]
    #[serde(default)]
    pub clear_ssl_key: bool,
    #[validate(required, min_value(1), max_value(60), label = "tiempo de conexión")]
    pub connect_timeout: i32,
    #[validate(max_length(63), label = "nombre de aplicación")]
    pub application_name: Option<String>,
    #[validate(max_length(255), label = "search_path")]
    pub search_path: Option<String>,
    #[validate(min_value(0), max_value(3600000), label = "statement_timeout")]
    pub statement_timeout_ms: Option<i32>,
    #[serde(default)]
    pub read_only: bool,
    /// Whether the connection goes through SSH. The `ssh_` fields only count when it does.
    #[fill(skip)]
    #[serde(default)]
    pub ssh: bool,
    #[fill(skip)]
    #[validate(max_length(253), label = "servidor SSH")]
    pub ssh_host: Option<String>,
    #[fill(skip)]
    #[validate(min_value(1), max_value(65535), label = "puerto SSH")]
    pub ssh_port: Option<i32>,
    #[fill(skip)]
    #[validate(max_length(128), label = "usuario SSH")]
    pub ssh_user: Option<String>,
    #[fill(skip)]
    #[validate(one_of("password", "key"), label = "identificación SSH")]
    pub ssh_auth: Option<String>,
    #[fill(skip)]
    #[validate(max_length(1024), label = "contraseña SSH")]
    pub ssh_password: Option<String>,
    #[fill(skip)]
    #[validate(max_length(16384), label = "clave privada SSH")]
    pub ssh_key: Option<String>,
    #[fill(skip)]
    #[validate(max_length(1024), label = "frase de paso")]
    pub ssh_key_passphrase: Option<String>,
    #[fill(skip)]
    #[validate(max_length(64), label = "huella del servidor SSH")]
    pub ssh_host_key: Option<String>,
}

impl ProfileForm {
    /// The database to open, or an empty string for "whichever the login can enter".
    fn database(&self) -> String {
        self.dbname.as_deref().map(str::trim).unwrap_or_default().to_owned()
    }

    /// What to connect with: the form's values, and the saved secrets for the ones left blank.
    pub fn spec(&self, saved: Option<&ConnectionProfile>) -> ConnectionSpec {
        let saved_password = saved
            .filter(|_| !self.clear_password)
            .and_then(|profile| profile.password.as_deref());
        let saved_key = saved
            .filter(|_| !self.clear_ssl_key)
            .and_then(|profile| profile.ssl_key.as_deref());

        ConnectionSpec {
            host: self.host.trim().to_owned(),
            port: self.port,
            username: self.username.clone(),
            password: self.password.clone().or_else(|| saved_password.cloned()),
            dbname: self.database(),
            ssl_mode: self.ssl_mode.clone(),
            ssl_ca: self.ssl_ca.clone(),
            ssl_cert: self.ssl_cert.clone(),
            ssl_key: self.ssl_key.clone().or_else(|| saved_key.cloned()),
            connect_timeout: self.connect_timeout,
            application_name: self.application_name.clone(),
            search_path: self.search_path.clone(),
            statement_timeout_ms: self.statement_timeout_ms,
            read_only: self.read_only,
            ssh: self.ssh_spec(saved),
        }
    }

    fn ssh_spec(&self, saved: Option<&ConnectionProfile>) -> Option<SshSpec> {
        if !self.ssh {
            return None;
        }

        // A saved secret only ever goes to the server it was saved for, which that server's key identifies: another
        // fingerprint means typing it again.
        let saved = saved.filter(|profile| profile.ssh_host_key.is_some() && profile.ssh_host_key == self.ssh_host_key);
        let auth = self.ssh_auth.clone().unwrap_or_else(|| "password".to_owned());
        let (mut password, mut key, mut passphrase) = (None, None, None);

        if auth == "key" {
            let saved_key = saved.and_then(|profile| profile.ssh_key.as_deref());

            // A new key comes with its own passphrase, or with none.
            passphrase = self.ssh_key_passphrase.clone().or_else(|| {
                saved
                    .filter(|_| self.ssh_key.is_none())
                    .and_then(|profile| profile.ssh_key_passphrase.as_deref().cloned())
            });
            key = self.ssh_key.clone().or_else(|| saved_key.cloned());
        } else {
            password = self
                .ssh_password
                .clone()
                .or_else(|| saved.and_then(|profile| profile.ssh_password.as_deref().cloned()));
        }

        Some(SshSpec {
            host: self.ssh_host.as_deref().map(str::trim).unwrap_or_default().to_owned(),
            port: self.ssh_port.unwrap_or(22),
            user: self.ssh_user.clone().unwrap_or_default(),
            auth,
            password,
            key,
            passphrase,
            host_key: self.ssh_host_key.clone().unwrap_or_default(),
        })
    }

    /// The field and the message when this installation doesn't allow connecting where the form says. Through SSH
    /// the list applies to the SSH server: what lies behind it is that server's to decide.
    pub fn refused_host(&self, config: &Pgweb) -> Option<(&'static str, &'static str)> {
        let (field, host) = match &self.ssh_host {
            Some(host) if self.ssh => ("ssh_host", host),
            _ => ("host", &self.host),
        };

        (!config.profile_host_allowed(host.trim())).then_some((field, "Este servidor no está permitido."))
    }

    /// Fails the form when the server, the name or the settings can't be used. `saved` is the profile being edited, if any.
    pub async fn check(&self, config: &Pgweb, account: i64, saved: Option<&ConnectionProfile>) -> laravel::Result<()> {
        if let Some((field, message)) = self.refused_host(config) {
            let mut errors = InvalidInput::new();

            errors.add(field, message);

            return Err(errors.into());
        }

        if saved.is_none() && self.password.is_none() && !self.clear_password {
            invalid!(password => "Escribe la contraseña o marca que se pida al abrir la conexión.");
        }

        // A profile that asks for its password has none to check yet; the settings around it still must be valid.
        let mut spec = self.spec(saved);

        spec.password.get_or_insert_with(String::new);

        if let Some(ssh) = &spec.ssh {
            check_ssh(ssh)?;
        }

        if let Err(message) = spec.params() {
            invalid!(host => message);
        }

        let taken = ConnectionProfile::query()
            .filter(ConnectionProfile::account_id.eq(account) & ConnectionProfile::name.eq(self.name.as_str()))
            .first()
            .await?
            .is_some_and(|other| Some(other.id) != saved.map(|profile| profile.id));

        if taken {
            invalid!(name => "Ya tienes una conexión con ese nombre.");
        }

        Ok(())
    }
}

/// The `ssh_` columns of a profile. They are always written together, so that nothing is left over from a tunnel
/// that was turned off or from another way of logging in.
struct TunnelColumns {
    host: Option<String>,
    port: i32,
    user: Option<String>,
    auth: String,
    password: Option<String>,
    key: Option<String>,
    passphrase: Option<String>,
    host_key: Option<String>,
}

impl TunnelColumns {
    fn of(ssh: Option<SshSpec>) -> Self {
        match ssh {
            Some(ssh) => Self {
                host: Some(ssh.host),
                port: ssh.port,
                user: Some(ssh.user),
                auth: ssh.auth,
                password: ssh.password,
                key: ssh.key,
                passphrase: ssh.passphrase,
                host_key: Some(ssh.host_key),
            },
            None => Self {
                host: None,
                port: 22,
                user: None,
                auth: "password".to_owned(),
                password: None,
                key: None,
                passphrase: None,
                host_key: None,
            },
        }
    }
}

/// What is missing from the tunnel, said on the field it belongs to.
fn check_ssh(ssh: &SshSpec) -> laravel::Result<()> {
    if ssh.host.is_empty() {
        invalid!(ssh_host => "Escribe el servidor SSH.");
    }

    if ssh.user.is_empty() {
        invalid!(ssh_user => "Escribe el usuario SSH.");
    }

    if ssh.host_key.is_empty() {
        invalid!(ssh_host_key => "Lee la huella del servidor SSH y confirma que es la suya.");
    }

    if ssh.auth == "key" && ssh.key.is_none() {
        invalid!(ssh_key => "Añade la clave privada SSH.");
    }

    if ssh.auth == "password" && ssh.password.is_none() {
        invalid!(ssh_password => "Escribe la contraseña SSH.");
    }

    // What is left is the shape of the values, and the fingerprint is the one typed by hand that goes wrong.
    if let Err(message) = ssh.tunnel(Duration::from_secs(1)) {
        invalid!(ssh_host_key => message);
    }

    Ok(())
}

pub fn account(session: &Session) -> laravel::Result<i64> {
    connections::account_id(session).ok_or_else(|| laravel::abort(403))
}

/// A profile of this account. Another account's profile is a 404, so ids can't be probed.
pub async fn owned(session: &Session, id: i64) -> laravel::Result<ConnectionProfile> {
    ConnectionProfile::query()
        .filter(ConnectionProfile::id.eq(id) & ConnectionProfile::account_id.eq(account(session)?))
        .first_or_fail()
        .await
}

pub async fn index(session: Session, connections: Inject<Connections>) -> laravel::Result<Page> {
    let profiles = ConnectionProfile::query()
        .filter(ConnectionProfile::account_id.eq(account(&session)?))
        .order_by(ConnectionProfile::name)
        .get()
        .await?;
    let principal = connections.principal(&session)?;
    let active = match connections::active_target(&session) {
        Target::Principal => "principal".to_owned(),
        Target::Profile(id) => format!("profile:{id}"),
    };

    Ok(inertia::render(
        "Connections/Index",
        props! {
            profiles => profiles.iter().map(ConnectionProfile::summary).collect::<Vec<_>>(),
            principal => serde_json::json!({
                "host": principal.host,
                "port": principal.port,
                "user": principal.user,
            }),
            active,
        },
    ))
}

pub async fn store(
    session: Session,
    config: Section<Pgweb>,
    Valid(form): Valid<ProfileForm>,
) -> laravel::Result<Redirect> {
    let account = account(&session)?;

    form.check(&config, account, None).await?;

    let tunnel = TunnelColumns::of(form.ssh_spec(None));

    create!(ConnectionProfile {
        account_id: account,
        password: form.password.clone(),
        ssl_key: form.ssl_key.clone(),
        dbname: form.database(),
        ssh_host: tunnel.host,
        ssh_port: tunnel.port,
        ssh_user: tunnel.user,
        ssh_auth: tunnel.auth,
        ssh_password: tunnel.password,
        ssh_key: tunnel.key,
        ssh_key_passphrase: tunnel.passphrase,
        ssh_host_key: tunnel.host_key,
        ..&form
    })
    .await?;

    crate::http::toast::success("Conexión guardada.")?;

    Ok(Redirect::back())
}

pub async fn update(
    session: Session,
    config: Section<Pgweb>,
    Params(id): Params<i64>,
    Valid(form): Valid<ProfileForm>,
) -> laravel::Result<Redirect> {
    let mut profile = owned(&session, id).await?;

    form.check(&config, profile.account_id, Some(&profile)).await?;

    // Before anything changes: what is reused depends on what the profile holds now.
    let tunnel = TunnelColumns::of(form.ssh_spec(Some(&profile)));

    update!(profile {
        dbname: form.database(),
        ssh_host: tunnel.host,
        ssh_port: tunnel.port,
        ssh_user: tunnel.user,
        ssh_auth: tunnel.auth,
        ssh_password: tunnel.password,
        ssh_key: tunnel.key,
        ssh_key_passphrase: tunnel.passphrase,
        ssh_host_key: tunnel.host_key,
        ..&form
    })
    .await?;

    if form.password.is_some() {
        update!(profile {
            password: form.password.clone()
        })
        .await?;
    } else if form.clear_password {
        update!(profile { password: None }).await?;
    }

    if form.ssl_key.is_some() {
        update!(profile {
            ssl_key: form.ssl_key.clone()
        })
        .await?;
    } else if form.clear_ssl_key {
        update!(profile { ssl_key: None }).await?;
    }

    crate::http::toast::success("Conexión actualizada.")?;

    Ok(Redirect::back())
}

pub async fn destroy(session: Session, Params(id): Params<i64>) -> laravel::Result<Response> {
    let profile = owned(&session, id).await?;

    if connections::active_target(&session) == Target::Profile(profile.id) {
        crate::http::toast::error("No puedes eliminar la conexión activa. Cambia a otra primero.")?;

        return Ok(middleware::refused(Redirect::back()));
    }

    profile.delete().await?;
    crate::http::toast::success("Conexión eliminada.")?;

    Ok(Redirect::back().into_response())
}
