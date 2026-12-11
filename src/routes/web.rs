use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::{
    active_connection, connection_copies, connection_tests, connections, databases, encodings, extensions, home,
    relations, roles, schemas, sessions, settings, settings_reload, tablespaces, tree_databases, tree_objects,
    tree_schemas,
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
        route.delete("/databases/{database}", databases::destroy);
        route.get("/databases/{database}/schemas/{schema}", schemas::show);
        route.get("/databases/{database}/schemas/{schema}/{kind}/{name}", relations::show);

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

        route.get("/tree/databases", tree_databases::index);
        route.get("/tree/databases/{database}/schemas", tree_schemas::index);
        route.get("/tree/databases/{database}/schemas/{schema}", tree_schemas::show);
        route.get(
            "/tree/databases/{database}/schemas/{schema}/{kind}",
            tree_objects::index,
        );

        route.middleware(ensure_root).group(|route| {
            route.get("/connections", connections::index);
            route.post("/connections", connections::store);
            route.put("/connections/{id}", connections::update);
            route.delete("/connections/{id}", connections::destroy);
            route.post("/connections/{id}/copy", connection_copies::store);
            route.post("/connection-tests", connection_tests::store);
            route.post("/active-connection", active_connection::store);
        });
    });

    route.fallback(async || laravel::abort(404));
}
