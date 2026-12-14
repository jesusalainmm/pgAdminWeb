use laravel::db::Transaction;

/// Sign-ins and changes, when `PGWEB_AUDIT` is on. No passwords, SQL or row values are kept.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("audit_log", |table| {
            table.id();
            // "host:port" of the server the login was for: its root users are the ones who may read the entry.
            table.string("server").length(270);
            table.string("username").length(63);
            table.string("ip").length(45);
            // Where it was done, which for a root can be another server than the login's.
            table.string("connection").length(400);
            table.string("action").length(80);
            table.text("target");
            table.text("detail");
            table.boolean("succeeded");
            table.timestamps();

            table.index(["server", "id"]);
            table.index(["created_at"]);
        })
        .await
}
