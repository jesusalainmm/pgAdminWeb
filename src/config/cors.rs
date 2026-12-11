use laravel::config;
use laravel::config::cors::{Allowed, Cors};

/// An admin tool has no cross-origin clients, so no path is shared.
#[config::section]
fn cors() -> Cors {
    Cors {
        paths: Vec::new(),
        methods: Allowed::Any,
        origins: Allowed::Any,
        origin_patterns: Vec::new(),
        headers: Allowed::Any,
        exposed_headers: Vec::new(),
        max_age: None,
        credentials: false,
    }
}
