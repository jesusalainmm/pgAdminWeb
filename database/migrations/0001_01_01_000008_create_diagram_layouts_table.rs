use laravel::db::Transaction;

/// Where a login left the tables of a database's diagram.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("diagram_layouts", |table| {
            table.id();
            table.string("owner").length(400);
            // Host, port and SSH server: the same database name lives on many.
            table.string("server").length(600);
            table.string("database_name").length(63);
            table.text("positions");
            table.timestamps();

            table.unique(["owner", "server", "database_name"]);
        })
        .await
}
