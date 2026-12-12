use laravel::db::Transaction;

/// Scripts a login saved by name to run again.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sql_bookmarks", |table| {
            table.id();
            table.string("owner").length(400);
            table.string("name").length(80);
            table.string("database_name").length(63);
            table.text("script");
            table.timestamps();

            table.unique(["owner", "name"]);
        })
        .await
}
