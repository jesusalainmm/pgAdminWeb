use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// Create a fresh application for tests, reading `.env.testing` or `.env` with the overrides below.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            // Test-only key, so tests run without a .env file (as in CI).
            ("APP_KEY", "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="),
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("BCRYPT_ROUNDS", "4"),
            ("BROADCAST_CONNECTION", "discard"),
            ("CACHE_STORE", "memory"),
            ("FEATURE_STORE", "memory"),
            ("INERTIA_SSR", "false"),
            ("MAIL_MAILER", "log"),
            ("OTEL_SDK_DISABLED", "true"),
            ("PGWEB_DEFAULT_HOST", "127.0.0.1"),
            ("PGWEB_ALLOWED_LOGIN_HOSTS", "127.0.0.1"),
            ("PGWEB_ALLOWED_PROFILE_HOSTS", ""),
            ("PGWEB_AUDIT", "false"),
            ("PGWEB_TRUSTED_PROXIES", ""),
            ("PGWEB_ROOT_ROLES", ""),
            ("QUEUE_CONNECTION", "sync"),
            ("SESSION_DRIVER", "memory"),
            ("WORKFLOW_STORE", "memory"),
        ])
        .refresh_database()
}
