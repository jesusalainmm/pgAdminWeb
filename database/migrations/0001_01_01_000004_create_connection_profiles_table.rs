use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("connection_profiles", |table| {
            table.id();
            table.foreign_id("account_id").constrained().cascade_on_delete();
            table.string("name").length(80);
            table.string("folder").length(80).nullable();
            table.string("color").length(7).nullable();
            table.string("host");
            table.integer("port").default(5432);
            table.string("username").length(63);
            // Null means the password is asked for each time the profile is opened.
            table.text("password").nullable();
            table.string("dbname").length(63).default("postgres");
            table.string("ssl_mode").length(16).default("prefer");
            table.text("ssl_ca").nullable();
            table.text("ssl_cert").nullable();
            table.text("ssl_key").nullable();
            table.integer("connect_timeout").default(5);
            table.string("application_name").length(63).nullable();
            table.string("search_path").nullable();
            table.integer("statement_timeout_ms").nullable();
            table.boolean("read_only").default(false);
            table.string("last_version").length(32).nullable();
            table.timestamp("last_connected_at").nullable();
            table.timestamps();

            table.unique(["account_id", "name"]);
        })
        .await
}
