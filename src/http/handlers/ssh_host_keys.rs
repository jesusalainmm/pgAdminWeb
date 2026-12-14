use std::time::Duration;

use laravel::config::Section;
use laravel::prelude::*;
use pg_engine::tunnel::host_key;
use serde::Serialize;

use crate::config::pgweb::Pgweb;
use crate::connections;

#[laravel::input]
#[validate(anyone)]
pub struct Server {
    #[validate(required, max_length(253), label = "servidor SSH")]
    ssh_host: String,
    #[validate(required, min_value(1), max_value(65535), label = "puerto SSH")]
    ssh_port: i32,
}

#[derive(Serialize)]
pub struct Shown {
    ok: bool,
    message: Option<String>,
    algorithm: Option<String>,
    fingerprint: Option<String>,
}

/// Reads the key an SSH server presents, for the person to compare with the real one before the profile pins it.
/// Nothing is sent to that server: no user, no secret.
pub async fn store(config: Section<Pgweb>, Valid(server): Valid<Server>) -> laravel::Result<Json<Shown>> {
    let refused = |message: String| {
        Ok(Json(Shown {
            ok: false,
            message: Some(message),
            algorithm: None,
            fingerprint: None,
        }))
    };
    let host = server.ssh_host.trim();

    if !config.profile_host_allowed(host) {
        return refused("Este servidor no está permitido.".to_owned());
    }

    let port = u16::try_from(server.ssh_port).unwrap_or_default();

    match host_key(host, port, Duration::from_secs(10)).await {
        Ok(key) => Ok(Json(Shown {
            ok: true,
            message: None,
            algorithm: Some(key.algorithm),
            fingerprint: Some(key.fingerprint),
        })),
        Err(error) => refused(connections::describe(&error)),
    }
}
