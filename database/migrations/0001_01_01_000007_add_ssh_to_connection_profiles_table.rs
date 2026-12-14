use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("connection_profiles", |table| {
            // Null host means a direct connection, and then the other `ssh_` columns mean nothing.
            table.string("ssh_host").nullable();
            table.integer("ssh_port").default(22);
            table.string("ssh_user").length(128).nullable();
            table.string("ssh_auth").length(16).default("password");
            table.text("ssh_password").nullable();
            table.text("ssh_key").nullable();
            table.text("ssh_key_passphrase").nullable();
            // The fingerprint of the only server the secrets above may be sent to.
            table.string("ssh_host_key").length(64).nullable();
        })
        .await
}
