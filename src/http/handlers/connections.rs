use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::config::pgweb::Pgweb;
use crate::connections::{self, Connections, Target};
use crate::models::{ConnectionProfile, ConnectionSpec};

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
        }
    }

    /// Fails the form when the server, the name or the settings can't be used. `saved` is the profile being edited, if any.
    pub async fn check(&self, config: &Pgweb, account: i64, saved: Option<&ConnectionProfile>) -> laravel::Result<()> {
        if !config.profile_host_allowed(self.host.trim()) {
            invalid!(host => "Este servidor no está permitido.");
        }

        if saved.is_none() && self.password.is_none() && !self.clear_password {
            invalid!(password => "Escribe la contraseña o marca que se pida al abrir la conexión.");
        }

        // A profile that asks for its password has none to check yet; the settings around it still must be valid.
        let mut spec = self.spec(saved);

        spec.password.get_or_insert_with(String::new);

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

    create!(ConnectionProfile {
        account_id: account,
        password: form.password.clone(),
        ssl_key: form.ssl_key.clone(),
        dbname: form.database(),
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

    update!(profile { ..&form }).await?;
    update!(profile {
        dbname: form.database()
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

pub async fn destroy(session: Session, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    let profile = owned(&session, id).await?;

    if connections::active_target(&session) == Target::Profile(profile.id) {
        crate::http::toast::error("No puedes eliminar la conexión activa. Cambia a otra primero.")?;

        return Ok(Redirect::back());
    }

    profile.delete().await?;
    crate::http::toast::success("Conexión eliminada.")?;

    Ok(Redirect::back())
}
