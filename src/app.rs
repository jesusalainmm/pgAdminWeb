use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::TrimStrings;
use laravel::{Application, inertia};

use crate::config::pgweb::Pgweb;
use crate::http::middleware::{HandleInertiaRequests, Refused, audit_changes, no_store, security_headers};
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
            // For the audit log.
            errors.respond(|mut response, _, _| {
                response.extensions_mut().insert(Refused);
                response
            });
        })
        .with_middleware(|middleware, config| {
            let proxies: Vec<String> = config
                .section::<Pgweb>()
                .trusted_proxies
                .iter()
                .map(|proxy| proxy.trim().to_owned())
                .filter(|proxy| !proxy.is_empty())
                .collect();

            if !proxies.is_empty() {
                middleware.trust_proxies(proxies);
            }

            // Spaces can be part of these, as of `password`, which is already left alone.
            middleware.replace(TrimStrings::except(["ssh_password", "ssh_key_passphrase"]));
            middleware.append(security_headers);

            let encrypt_history = config.app.url.starts_with("https://");

            middleware.web(move |web| {
                web.append(inertia::middleware(HandleInertiaRequests { encrypt_history }));
                web.append(no_store);
                web.append(audit_changes);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
