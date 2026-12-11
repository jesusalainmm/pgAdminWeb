use laravel::db::Transaction;

/// A PostgreSQL login that has root access. It owns the connection profiles it saves.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("accounts", |table| {
            table.id();
            table.string("host");
            table.integer("port");
            table.string("username");
            table.timestamp("last_login_at").nullable();
            table.timestamps();

            table.unique(["host", "port", "username"]);
        })
        .await
}
