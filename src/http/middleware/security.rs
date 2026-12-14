//! Response headers that limit what a browser may do with the app's pages. `X-Frame-Options` and `nosniff` are
//! already added by the framework.

use laravel::http::{Next, Request, Response, middleware};
use laravel::view;

/// Hashed by Vite, so a new build has new names.
const BUILT_ASSETS: &str = "/build/assets/";

#[middleware]
pub async fn security_headers(request: Request, next: Next) -> Response {
    let nonce = laravel::str::random(32);

    view::use_csp_nonce(&nonce);

    let app = &laravel::config().app;
    let https = app.url.starts_with("https://");
    // The Vite dev server is another origin; `public/hot` says which while it runs.
    let dev_server = app
        .env
        .is_local()
        .then(|| std::fs::read_to_string(app.public_path("hot")).ok())
        .flatten();
    let asset = request.path().starts_with(BUILT_ASSETS);

    let mut response = next.run(request).await;

    response = response
        .with_header("content-security-policy", policy(&nonce, dev_server.as_deref()))
        .with_header("referrer-policy", "same-origin")
        .with_header(
            "permissions-policy",
            "camera=(), geolocation=(), microphone=(), payment=(), usb=()",
        )
        .with_header("cross-origin-opener-policy", "same-origin")
        .with_header("cross-origin-resource-policy", "same-origin");

    if https {
        response = response.with_header("strict-transport-security", "max-age=31536000");
    }

    if asset && response.status().is_success() {
        response = response.with_header("cache-control", "public, max-age=31536000, immutable");
    }

    response
}

/// Pages and data of a signed-in session are not to be kept by the browser or anything between.
#[middleware]
pub async fn no_store(request: Request, next: Next) -> Response {
    next.run(request).await.with_header("cache-control", "no-store")
}

/// Scripts run only from the app itself or with this request's nonce. Styles may be inline: the editor, the
/// diagram and the icons add their own at run time.
fn policy(nonce: &str, dev_server: Option<&str>) -> String {
    let dev = dev_server.map(str::trim).filter(|origin| !origin.is_empty());
    // Hot reload talks over a WebSocket to the same address, and the dev client starts a worker from a blob.
    let (extra, socket, worker) = match dev {
        Some(origin) => (
            format!(" {origin}"),
            format!(" {}", origin.replacen("http", "ws", 1)),
            "; worker-src 'self' blob:",
        ),
        None => (String::new(), String::new(), ""),
    };

    format!(
        "default-src 'self'{extra}; script-src 'self' 'nonce-{nonce}'{extra}; style-src 'self' 'unsafe-inline'{extra}; \
         img-src 'self' data:{extra}; font-src 'self' data:{extra}; connect-src 'self'{extra}{socket}; \
         object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'self'{worker}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_need_the_nonce_and_nothing_else_is_inline() {
        let policy = policy("abc", None);

        assert!(policy.contains("script-src 'self' 'nonce-abc';"), "{policy}");
        assert!(policy.contains("connect-src 'self';"), "{policy}");
        assert!(!policy.contains("unsafe-eval"), "{policy}");
        assert!(!policy.contains("http"), "{policy}");
    }

    #[test]
    fn the_dev_server_and_its_socket_are_let_in_while_it_runs() {
        let policy = policy("abc", Some("http://localhost:5174\n"));

        assert!(
            policy.contains("script-src 'self' 'nonce-abc' http://localhost:5174;"),
            "{policy}"
        );
        assert!(
            policy.contains("connect-src 'self' http://localhost:5174 ws://localhost:5174;"),
            "{policy}"
        );
    }
}
