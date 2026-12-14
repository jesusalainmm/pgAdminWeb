//! The headers every response carries.

use laravel::testing::prelude::*;

#[laravel::test]
async fn pages_run_no_script_but_their_own_and_are_not_stored(app: Application) {
    let page = app.get("/login").await;

    page.assert_status(200)
        .assert_header("cache-control", "no-store")
        .assert_header("referrer-policy", "same-origin")
        .assert_header("x-frame-options", "SAMEORIGIN")
        .assert_header("cross-origin-opener-policy", "same-origin")
        .assert_header_missing("strict-transport-security")
        .assert_header_contains("content-security-policy", "object-src 'none'");

    let policy = page.header("content-security-policy").unwrap().to_owned();
    let nonce = policy
        .split_once("script-src 'self' 'nonce-")
        .and_then(|(_, rest)| rest.split_once('\''))
        .map(|(nonce, _)| nonce)
        .unwrap();

    // The inline script that sets the theme runs only with the response's nonce.
    page.assert_see(&format!(r#"<script nonce="{nonce}">"#));
}

#[laravel::test]
async fn responses_outside_the_pages_carry_the_policy_too(app: Application) {
    app.get("/no-such-page")
        .await
        .assert_status(404)
        .assert_header_present("content-security-policy");
}

fn behind_https() -> Application {
    app::testing::configure()
        .with_env("APP_URL", "https://pgadmin.example.com")
        .create()
}

#[laravel::test(app = behind_https)]
async fn https_is_kept_once_the_app_is_served_over_it(app: Application) {
    app.get("/login")
        .await
        .assert_header("strict-transport-security", "max-age=31536000");
}
