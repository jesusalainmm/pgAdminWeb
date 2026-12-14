use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};
use pg_engine::{ActiveConnection, SslMode};

use crate::audit::{self, Actor};
use crate::config::pgweb::Pgweb;
use crate::connections::{self, ConnectionView, Connections, Login};
use crate::models::{Account, AuditEvent};

#[laravel::input]
#[validate(anyone)]
pub struct LoginForm {
    #[validate(required, max_length(253), label = "host")]
    host: String,
    #[validate(required, min_value(1), max_value(65535), label = "puerto")]
    port: u16,
    #[validate(required, max_length(63), label = "usuario")]
    username: String,
    #[validate(required, label = "contraseña")]
    password: String,
    #[validate(max_length(63), label = "base de datos")]
    dbname: Option<String>,
    #[validate(
        one_of("disable", "allow", "prefer", "require", "verify-ca", "verify-full"),
        label = "modo SSL"
    )]
    ssl_mode: Option<String>,
}

pub async fn create(config: Section<Pgweb>) -> Page {
    inertia::render(
        "Auth/Login",
        props! {
            defaultHost => config.default_host.clone(),
            defaultPort => config.default_port,
            hostLocked => config.allowed_login_hosts.iter().all(|host| host.trim().is_empty()),
        },
    )
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    config: Section<Pgweb>,
    input: ValidRequest<LoginForm>,
) -> laravel::Result<Redirect> {
    let host = input.host.trim().to_ascii_lowercase();

    if !config.login_host_allowed(&host) {
        invalid!(host => "Este servidor no está permitido.");
    }

    // Counts failures per client, user and server, so one wrong password doesn't lock out other users.
    let limit = Limit::per_minute(5);
    let key = format!(
        "login:{}|{}@{host}:{}",
        input.request().ip(),
        input.username.to_lowercase(),
        input.port
    );

    rate_limit::check(&key, limit).await??;

    let login = Login {
        host,
        port: input.port,
        user: input.username.clone(),
        password: input.password.clone(),
        dbname: input.dbname.clone().unwrap_or_default(),
        ssl_mode: input
            .ssl_mode
            .as_deref()
            .and_then(|mode| mode.parse::<SslMode>().ok())
            .unwrap_or_default(),
    };
    let params = login.params();

    let active = match ActiveConnection::open(params.clone()).await {
        Ok(active) => active,
        Err(error) => {
            let reason = connections::describe(&error);

            rate_limit::hit(&key, limit).await?;
            audit::record(
                &config,
                AuditEvent {
                    server: format!("{}:{}", login.host, login.port),
                    username: login.user.clone(),
                    ip: input.request().ip().to_string(),
                    action: "Intento de inicio de sesión fallido".to_owned(),
                    detail: reason.clone(),
                    ..AuditEvent::default()
                },
            )
            .await;

            invalid!(username => reason);
        }
    };

    let root = active.client(None).await?.is_root(&config.root_roles).await?;
    let account = if root {
        Some(
            Account::update_or_create(
                Account::host.eq(login.host.as_str())
                    & Account::port.eq(i32::from(login.port))
                    & Account::username.eq(login.user.as_str()),
                create!(Account {
                    last_login_at: Some(laravel::now()),
                    ..
                }),
            )
            .await?,
        )
    } else {
        None
    };

    let view = ConnectionView::new("Principal", None, &params, active.info());

    connections.sign_in(&session, &login, active, &view, root, account.map(|account| account.id))?;
    rate_limit::clear(&key).await?;
    // Whatever another sign-in left in this browser's history stays unreadable.
    inertia::clear_history()?;

    if let Some(actor) = Actor::of(&session, &connections) {
        let ip = input.request().ip();

        audit::record(&config, actor.did(ip, "Inició sesión", true)).await;
    }

    Ok(redirect!(super::home::show))
}

pub async fn destroy(session: Session, connections: Inject<Connections>) -> laravel::Result<Redirect> {
    connections.sign_out(&session)?;
    inertia::clear_history()?;

    Ok(redirect!(create))
}
