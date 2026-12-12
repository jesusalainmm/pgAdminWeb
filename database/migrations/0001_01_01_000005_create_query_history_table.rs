use laravel::db::Transaction;

/// What ran in the SQL editor, by the login that signed in.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("query_history", |table| {
            table.id();
            table.string("owner").length(400);
            table.string("connection");
            table.string("database_name").length(63);
            // Encrypted, with passwords already taken out.
            table.text("script");
            table.boolean("succeeded");
            table.integer("duration_ms");
            table.timestamps();

            table.index(["owner", "id"]);
        })
        .await
}
