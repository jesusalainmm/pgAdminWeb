use laravel::model::create;
use laravel::prelude::*;

use super::connections::owned;
use crate::models::ConnectionProfile;

pub async fn store(session: Session, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    let original = owned(&session, id).await?;
    let name = free_name(&original).await?;

    create!(ConnectionProfile {
        account_id: original.account_id,
        name: name.as_str(),
        folder: original.folder.clone(),
        color: original.color.clone(),
        host: original.host.clone(),
        port: original.port,
        username: original.username.clone(),
        password: original.password.clone(),
        dbname: original.dbname.clone(),
        ssl_mode: original.ssl_mode.clone(),
        ssl_ca: original.ssl_ca.clone(),
        ssl_cert: original.ssl_cert.clone(),
        ssl_key: original.ssl_key.clone(),
        connect_timeout: original.connect_timeout,
        application_name: original.application_name.clone(),
        search_path: original.search_path.clone(),
        statement_timeout_ms: original.statement_timeout_ms,
        read_only: original.read_only,
        ssh_host: original.ssh_host.clone(),
        ssh_port: original.ssh_port,
        ssh_user: original.ssh_user.clone(),
        ssh_auth: original.ssh_auth.clone(),
        ssh_password: original.ssh_password.clone(),
        ssh_key: original.ssh_key.clone(),
        ssh_key_passphrase: original.ssh_key_passphrase.clone(),
        ssh_host_key: original.ssh_host_key.clone(),
        ..
    })
    .await?;

    crate::http::toast::success("Conexión duplicada.")?;

    Ok(Redirect::back())
}

/// "Nombre (copia)", then "Nombre (copia 2)" and so on, within 80 characters.
async fn free_name(original: &ConnectionProfile) -> laravel::Result<String> {
    let base: String = original.name.chars().take(60).collect();

    for number in 1..=50 {
        let name = if number == 1 {
            format!("{base} (copia)")
        } else {
            format!("{base} (copia {number})")
        };
        let taken = ConnectionProfile::query()
            .filter(ConnectionProfile::account_id.eq(original.account_id) & ConnectionProfile::name.eq(name.as_str()))
            .exists()
            .await?;

        if !taken {
            return Ok(name);
        }
    }

    Err(laravel::abort_with(409, "Hay demasiadas copias de esta conexión."))
}
