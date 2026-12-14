use laravel::http::middleware::{LimitBody, LimitUploads, Throttle, Timeout};
use laravel::prelude::*;

use crate::config::pgweb::IMPORT_CEILING_MB;
use crate::http::handlers::{
    active_connection, activity, activity_cancellations, connection_copies, connection_tests, connections,
    database_copies, database_operations, database_privileges, database_sql, databases, designer, designer_layouts,
    encodings, extensions, home, relation_columns, relation_constraint_validations, relation_constraints,
    relation_indexes, relation_maintenance, relation_operations, relation_references, relation_rows, relation_search,
    relation_sql, relations, roles, schema_ddl, schema_operations, schema_privileges, schema_relations, schema_sql,
    schema_tables, schema_truncations, schemas, sessions, settings, settings_reload, sql_bookmarks, sql_cancellations,
    sql_changes, sql_completions, sql_explanations, sql_history, sql_runs, sql_sessions, ssh_host_keys, tablespaces,
    tree_databases, tree_objects, tree_schemas,
};
use crate::http::handlers::{audit_log, query_builder, query_builder_queries};
use crate::http::handlers::{
    database_exports, database_imports, downloads, exports, imports, relation_exports, relation_imports,
    schema_exports, sql_exports,
};
use crate::http::handlers::{
    domain_constraints, domains, foreign_imports, foreign_servers, publications, relation_definitions,
    relation_partitions, relation_policies, relation_refreshes, relation_security, relation_sequences,
    relation_triggers, routine_calls, routine_definitions, routines, schema_sequences, schema_views, subscriptions,
    type_attributes, type_values, types, user_mappings,
};
use crate::http::middleware::{ensure_connected, ensure_root, redirect_if_connected};

pub fn routes(route: &mut Router) {
    route.middleware(redirect_if_connected).group(|route| {
        route.get("/login", sessions::create);
        route
            .post("/login", sessions::store)
            .middleware(Throttle::per_minute(30).bucket("login"));
    });

    route.middleware(ensure_connected).group(|route| {
        route.get("/", home::show);
        route.post("/logout", sessions::destroy);

        route.post("/databases", databases::store);
        route.get("/databases/{database}", databases::show);
        route.put("/databases/{database}", databases::update);
        route.delete("/databases/{database}", databases::destroy);
        route.get("/databases/{database}/operations", database_operations::show);
        route.post("/databases/{database}/copies", database_copies::store);
        route.get("/databases/{database}/designer", designer::show);
        route.post("/databases/{database}/designer/layout", designer_layouts::store);
        route.delete("/databases/{database}/designer/layout", designer_layouts::destroy);
        route.get("/databases/{database}/query-builder", query_builder::show);
        route.post(
            "/databases/{database}/query-builder/queries",
            query_builder_queries::store,
        );
        route.get("/databases/{database}/privileges", database_privileges::show);
        route.put("/databases/{database}/privileges", database_privileges::update);

        route.post("/databases/{database}/schemas", schemas::store);
        route.get("/databases/{database}/schemas/{schema}", schemas::show);
        route.put("/databases/{database}/schemas/{schema}", schemas::update);
        route.delete("/databases/{database}/schemas/{schema}", schemas::destroy);
        route.get(
            "/databases/{database}/schemas/{schema}/operations",
            schema_operations::show,
        );
        route.get(
            "/databases/{database}/schemas/{schema}/privileges",
            schema_privileges::show,
        );
        route.put(
            "/databases/{database}/schemas/{schema}/privileges",
            schema_privileges::update,
        );
        route.post(
            "/databases/{database}/schemas/{schema}/truncations",
            schema_truncations::store,
        );
        route.delete(
            "/databases/{database}/schemas/{schema}/relations",
            schema_relations::destroy,
        );
        route.post("/databases/{database}/schemas/{schema}/tables", schema_tables::store);
        route.get("/databases/{database}/schemas/{schema}/ddl", schema_ddl::show);
        route.get("/databases/{database}/schemas/{schema}/{kind}/{name}", relations::show);
        route.put(
            "/databases/{database}/schemas/{schema}/{kind}/{name}",
            relations::update,
        );
        route.delete(
            "/databases/{database}/schemas/{schema}/{kind}/{name}",
            relations::destroy,
        );
        route.get(
            "/databases/{database}/schemas/{schema}/{kind}/{name}/operations",
            relation_operations::show,
        );
        route.get(
            "/databases/{database}/schemas/{schema}/{kind}/{name}/search",
            relation_search::show,
        );
        route.get(
            "/databases/{database}/schemas/{schema}/{kind}/{name}/rows",
            relation_rows::index,
        );
        route.post(
            "/databases/{database}/schemas/{schema}/{kind}/{name}/rows",
            relation_rows::store,
        );
        route.put(
            "/databases/{database}/schemas/{schema}/{kind}/{name}/rows",
            relation_rows::update,
        );
        route.delete(
            "/databases/{database}/schemas/{schema}/{kind}/{name}/rows",
            relation_rows::destroy,
        );
        route.get(
            "/databases/{database}/schemas/{schema}/{kind}/{name}/rows/create",
            relation_rows::create,
        );
        route.get(
            "/databases/{database}/schemas/{schema}/{kind}/{name}/rows/edit",
            relation_rows::edit,
        );
        // Changing a table's structure can rewrite it or check every row, which takes longer than the 30 seconds a
        // request gets.
        let base = "/databases/{database}/schemas/{schema}/{kind}/{name}";

        route.get(&format!("{base}/columns"), relation_columns::index);
        route.get(&format!("{base}/references/{{column}}"), relation_references::index);
        route
            .post(&format!("{base}/columns"), relation_columns::store)
            .middleware(Timeout::after(10.minutes()));
        route
            .put(&format!("{base}/columns/{{column}}"), relation_columns::update)
            .middleware(Timeout::after(10.minutes()));
        route
            .delete(&format!("{base}/columns/{{column}}"), relation_columns::destroy)
            .middleware(Timeout::after(10.minutes()));
        route
            .post(&format!("{base}/indexes"), relation_indexes::store)
            .middleware(Timeout::after(10.minutes()));
        route
            .put(&format!("{base}/indexes/{{index}}"), relation_indexes::update)
            .middleware(Timeout::after(10.minutes()));
        route
            .delete(&format!("{base}/indexes/{{index}}"), relation_indexes::destroy)
            .middleware(Timeout::after(10.minutes()));
        route
            .post(&format!("{base}/constraints"), relation_constraints::store)
            .middleware(Timeout::after(10.minutes()));
        route
            .put(
                &format!("{base}/constraints/{{constraint}}"),
                relation_constraints::update,
            )
            .middleware(Timeout::after(10.minutes()));
        route
            .delete(
                &format!("{base}/constraints/{{constraint}}"),
                relation_constraints::destroy,
            )
            .middleware(Timeout::after(10.minutes()));
        route
            .post(
                &format!("{base}/constraints/{{constraint}}/validation"),
                relation_constraint_validations::store,
            )
            .middleware(Timeout::after(10.minutes()));

        // A `VACUUM FULL` or a `REINDEX` of a big table takes longer than the 30 seconds a request gets.
        route
            .post(
                "/databases/{database}/schemas/{schema}/{kind}/{name}/maintenance",
                relation_maintenance::store,
            )
            .middleware(Timeout::after(10.minutes()));

        // Attaching a partition, refreshing a materialized view and the like read every row they concern.
        route.put(&format!("{base}/definition"), relation_definitions::update);
        route
            .post(&format!("{base}/refreshes"), relation_refreshes::store)
            .middleware(Timeout::after(10.minutes()));
        route.put(&format!("{base}/sequence"), relation_sequences::update);
        route.post(&format!("{base}/triggers"), relation_triggers::store);
        route.put(&format!("{base}/triggers/{{trigger}}"), relation_triggers::update);
        route.delete(&format!("{base}/triggers/{{trigger}}"), relation_triggers::destroy);
        route.put(&format!("{base}/security"), relation_security::update);
        route.post(&format!("{base}/policies"), relation_policies::store);
        route.put(&format!("{base}/policies/{{policy}}"), relation_policies::update);
        route.delete(&format!("{base}/policies/{{policy}}"), relation_policies::destroy);
        route
            .post(&format!("{base}/partitions"), relation_partitions::store)
            .middleware(Timeout::after(10.minutes()));
        route
            .delete(&format!("{base}/partitions"), relation_partitions::destroy)
            .middleware(Timeout::after(10.minutes()));
        route.post("/databases/{database}/schemas/{schema}/views", schema_views::store);
        route.post(
            "/databases/{database}/schemas/{schema}/sequences",
            schema_sequences::store,
        );

        route.get("/databases/{database}/routines", routines::index);
        route.post("/databases/{database}/routines", routines::store);
        route.get("/databases/{database}/routines/create", routines::create);
        route.get("/databases/{database}/routines/{routine}", routines::show);
        route.put("/databases/{database}/routines/{routine}", routines::update);
        route.delete("/databases/{database}/routines/{routine}", routines::destroy);
        route.put(
            "/databases/{database}/routines/{routine}/definition",
            routine_definitions::update,
        );
        route.get("/databases/{database}/routines/{routine}/call", routine_calls::show);

        let data_type = "/databases/{database}/types/{data_type}";

        route.get("/databases/{database}/types", types::index);
        route.post("/databases/{database}/types", types::store);
        route.get(data_type, types::show);
        route.put(data_type, types::update);
        route.delete(data_type, types::destroy);
        route.post(&format!("{data_type}/values"), type_values::store);
        route.put(&format!("{data_type}/values"), type_values::update);
        route.post(&format!("{data_type}/attributes"), type_attributes::store);
        route.delete(&format!("{data_type}/attributes"), type_attributes::destroy);
        route.put(&format!("{data_type}/domain"), domains::update);
        route
            .post(&format!("{data_type}/domain/constraints"), domain_constraints::store)
            .middleware(Timeout::after(10.minutes()));
        route
            .put(&format!("{data_type}/domain/constraints"), domain_constraints::update)
            .middleware(Timeout::after(10.minutes()));
        route.delete(&format!("{data_type}/domain/constraints"), domain_constraints::destroy);

        route.get("/databases/{database}/replication", publications::index);
        route.post("/databases/{database}/publications", publications::store);
        route.put("/databases/{database}/publications/{publication}", publications::update);
        route.delete(
            "/databases/{database}/publications/{publication}",
            publications::destroy,
        );
        // A subscription talks to another server, which may be slow to answer.
        route
            .post("/databases/{database}/subscriptions", subscriptions::store)
            .middleware(Timeout::after(2.minutes()));
        route
            .put(
                "/databases/{database}/subscriptions/{subscription}",
                subscriptions::update,
            )
            .middleware(Timeout::after(2.minutes()));
        route
            .delete(
                "/databases/{database}/subscriptions/{subscription}",
                subscriptions::destroy,
            )
            .middleware(Timeout::after(2.minutes()));

        route.get("/databases/{database}/foreign", foreign_servers::index);
        route.post("/databases/{database}/foreign-servers", foreign_servers::store);
        route.delete(
            "/databases/{database}/foreign-servers/{server}",
            foreign_servers::destroy,
        );
        route.post(
            "/databases/{database}/foreign-servers/{server}/mappings",
            user_mappings::store,
        );
        route.delete(
            "/databases/{database}/foreign-servers/{server}/mappings",
            user_mappings::destroy,
        );
        route
            .post(
                "/databases/{database}/foreign-servers/{server}/imports",
                foreign_imports::store,
            )
            .middleware(Timeout::after(10.minutes()));

        route.get("/sql", database_sql::index);
        route.get("/sql/history", sql_history::index);
        route.delete("/sql/history", sql_history::destroy);
        route.get("/sql/bookmarks", sql_bookmarks::index);
        route.post("/sql/bookmarks", sql_bookmarks::store);
        route.delete("/sql/bookmarks/{id}", sql_bookmarks::destroy);
        route.get("/databases/{database}/sql", database_sql::show);
        // A script may hold statements that take minutes, and be longer than the 2 MB a request may be once escaped.
        route
            .post("/databases/{database}/sql", sql_runs::store)
            .middleware(Timeout::after(11.minutes()))
            .middleware(LimitBody::megabytes(8));
        route
            .post("/databases/{database}/sql/explanations", sql_explanations::store)
            .middleware(Timeout::after(11.minutes()))
            .middleware(LimitBody::megabytes(8));
        route.post("/databases/{database}/sql/cancellations", sql_cancellations::store);
        route.post("/databases/{database}/sql/changes", sql_changes::store);
        route.get("/databases/{database}/sql/sessions/{tab}", sql_sessions::show);
        route.get("/databases/{database}/sql/completion", sql_completions::index);
        route.get("/databases/{database}/schemas/{schema}/sql", schema_sql::show);
        route.get(
            "/databases/{database}/schemas/{schema}/{kind}/{name}/sql",
            relation_sql::show,
        );

        route.get("/activity", activity::index);
        route.post("/activity/{pid}/cancellation", activity_cancellations::store);
        route.delete("/activity/{pid}", activity::destroy);

        route.get("/roles", roles::index);
        route.post("/roles", roles::store);
        route.put("/roles/{role}", roles::update);
        route.delete("/roles/{role}", roles::destroy);

        route.get("/settings", settings::index);
        route.post("/settings/reload", settings_reload::store);
        route.put("/settings/{name}", settings::update);
        route.delete("/settings/{name}", settings::destroy);

        route.get("/extensions", extensions::index);
        route.post("/extensions", extensions::store);
        route.put("/extensions/{name}", extensions::update);
        route.delete("/extensions/{name}", extensions::destroy);

        route.get("/tablespaces", tablespaces::index);
        route.get("/encodings", encodings::index);

        // A dump answers once `pg_dump` writes, which in a large database is not at once.
        route.get("/export", exports::show);
        route
            .post("/exports", exports::store)
            .middleware(Timeout::after(10.minutes()));
        route.get("/databases/{database}/export", database_exports::show);
        route
            .post("/databases/{database}/exports", database_exports::store)
            .middleware(Timeout::after(10.minutes()));
        route.get("/databases/{database}/schemas/{schema}/export", schema_exports::show);
        route.get(&format!("{base}/export"), relation_exports::show);
        route
            .post(&format!("{base}/exports"), relation_exports::store)
            .middleware(Timeout::after(10.minutes()));
        route
            .post("/databases/{database}/sql/exports", sql_exports::store)
            .middleware(Timeout::after(11.minutes()))
            .middleware(LimitBody::megabytes(8));
        route.get("/downloads/{ticket}", downloads::show);

        // The configured limit is checked by the handlers; this one only keeps the upload from being endless.
        let upload = IMPORT_CEILING_MB as usize + 1;

        route.get("/import", imports::index);
        route.get("/imports/{id}", imports::show);
        route.delete("/imports/{id}", imports::destroy);
        route.get("/databases/{database}/import", database_imports::show);
        route
            .post("/databases/{database}/imports", database_imports::store)
            .middleware(LimitUploads::megabytes(upload))
            .middleware(Timeout::after(10.minutes()));
        route.get(&format!("{base}/import"), relation_imports::show);
        route
            .post(&format!("{base}/imports"), relation_imports::store)
            .middleware(LimitUploads::megabytes(upload))
            .middleware(Timeout::after(10.minutes()));

        route.get("/tree/databases", tree_databases::index);
        route.get("/tree/databases/{database}/schemas", tree_schemas::index);
        route.get("/tree/databases/{database}/schemas/{schema}", tree_schemas::show);
        route.get(
            "/tree/databases/{database}/schemas/{schema}/{kind}",
            tree_objects::index,
        );

        route.middleware(ensure_root).group(|route| {
            route.get("/audit", audit_log::index);
            route.get("/connections", connections::index);
            route.post("/connections", connections::store);
            route.put("/connections/{id}", connections::update);
            route.delete("/connections/{id}", connections::destroy);
            route.post("/connections/{id}/copy", connection_copies::store);
            route.post("/connection-tests", connection_tests::store);
            route.post("/ssh-host-keys", ssh_host_keys::store);
            route.post("/active-connection", active_connection::store);
        });
    });

    route.fallback(async || laravel::abort(404));
}
