//! Needs the TLS-only server: `docker compose -f docker/compose.yml up -d --wait pgssl bastion`,
//! then `cargo test -p pg_engine -- --ignored`.

mod common;

use std::sync::Arc;
use std::time::Duration;

use pg_engine::tunnel::{SshAuth, SshOptions, Tunnel, host_key};
use pg_engine::{Client, ConnectionParams, Error, Secret, SslMode, connect};

use common::{BASTION, certs, code, ssl_params};

fn params(mode: SslMode, with_ca: bool) -> ConnectionParams {
    let mut params = ssl_params();
    params.ssl.mode = mode;
    params.ssl.ca_pem = with_ca.then(|| certs("ca.crt"));
    params
}

async fn open(params: &ConnectionParams) -> Client {
    connect(params)
        .await
        .unwrap_or_else(|error| panic!("{:?}: {error}", params.ssl.mode))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs docker compose pgssl"]
async fn every_mode_that_can_encrypt_connects_encrypted() {
    for (mode, with_ca) in [
        (SslMode::Prefer, false),
        (SslMode::Allow, false),
        (SslMode::Require, false),
        (SslMode::Require, true),
        (SslMode::VerifyCa, true),
        (SslMode::VerifyFull, true),
    ] {
        let client = open(&params(mode, with_ca)).await;

        assert!(client.info().ssl, "{mode:?} (ca: {with_ca}) should be encrypted");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs docker compose pgssl"]
async fn disable_is_rejected_by_a_tls_only_server() {
    let error = connect(&params(SslMode::Disable, false)).await.unwrap_err();

    assert!(matches!(&error, Error::Db(db) if db.code == "28000"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs docker compose pgssl"]
async fn verification_fails_when_the_ca_is_unknown() {
    for mode in [SslMode::VerifyCa, SslMode::VerifyFull] {
        let error = connect(&params(mode, false)).await.unwrap_err();

        assert!(
            error.to_string().to_lowercase().contains("certificate"),
            "{mode:?}: {error}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs docker compose pgssl"]
async fn verify_full_accepts_localhost_as_well_as_the_ip() {
    let mut params = params(SslMode::VerifyFull, true);
    params.host = "localhost".to_owned();

    assert!(open(&params).await.info().ssl);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs docker compose pgssl"]
async fn a_role_can_log_in_with_a_client_certificate() {
    let mut params = params(SslMode::VerifyFull, true);
    params.user = "certuser".to_owned();
    params.password = Secret::default();

    let without_certificate = connect(&params).await.unwrap_err();
    assert!(matches!(&without_certificate, Error::Db(_)), "{without_certificate:?}");

    params.ssl.client_cert_pem = Some(certs("client.crt"));
    params.ssl.client_key_pem = Some(Secret::new(certs("client.key")));

    let client = open(&params).await;
    assert_eq!(client.info().session_user, "certuser");
    assert!(client.info().ssl);
}

/// A tunnel through the bastion, which reaches this server as `pgssl` and as its container name.
async fn tunnel() -> Arc<Tunnel> {
    let limit = Duration::from_secs(10);
    let options = SshOptions {
        host: BASTION.0.to_owned(),
        port: BASTION.1,
        user: "tunnel".to_owned(),
        auth: SshAuth::Password(Secret::new("tunnel")),
        host_key: host_key(BASTION.0, BASTION.1, limit)
            .await
            .expect("docker compose -f docker/compose.yml up -d --wait bastion")
            .fingerprint,
        connect_timeout: limit,
    };

    Arc::new(Tunnel::new(options).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs docker compose pgssl and bastion"]
async fn through_ssh_the_certificate_is_checked_against_the_server_name() {
    let mut params = params(SslMode::VerifyFull, true);

    params.host = "pgssl".to_owned();
    params.port = 5432;
    params.tunnel = Some(tunnel().await);

    let client = open(&params).await;

    assert!(client.info().ssl);

    // Cancelling opens a connection of its own, which has to be encrypted and tunnelled too.
    let canceller = client.canceller();
    let cancel = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        canceller.cancel().await.unwrap();
    };
    let (result, ()) = tokio::join!(client.batch_execute("SELECT pg_sleep(30)"), cancel);

    assert_eq!(code(result.map_err(Error::from)), "57014");

    // The same server by a name its certificate doesn't have.
    params.host = "pgadminweb-pgssl-1".to_owned();

    let error = connect(&params).await.unwrap_err();

    assert!(error.to_string().to_lowercase().contains("certificate"), "{error}");
}
