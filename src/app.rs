use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::TrimStrings;
use laravel::{Application, inertia};

use crate::http::middleware::HandleInertiaRequests;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_routing(|routing, _| {
            routing.web(routes::web::routes).health("/up");
        })
        .with_errors(|errors, _| {
            // A form that fails validation flashes its input to the session, which isn't encrypted.
            errors.dont_flash(["ssl_key", "password", "ssh_password", "ssh_key", "ssh_key_passphrase"]);
        })
        .with_middleware(|middleware, _| {
            // Spaces can be part of these, as of `password`, which is already left alone.
            middleware.replace(TrimStrings::except(["ssh_password", "ssh_key_passphrase"]));
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
