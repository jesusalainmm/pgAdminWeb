//! SSH tunnels against the bastion and the servers behind it: `docker compose -f docker/compose.yml up -d --wait`.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::TryStreamExt;
use pg_engine::dump::{self, Contents, Dump};
use pg_engine::tunnel::{SshAuth, SshError, SshOptions, Tunnel, host_key};
use pg_engine::{ActiveConnection, ConnectionParams, Error, Secret, connect};
use tokio::io::copy_bidirectional;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{AbortHandle, JoinHandle, JoinSet};
use tokio::time::sleep;

use common::{BASTION, Scratch, TestServer, code, open, servers, service, ssh_key};

const LIMIT: Duration = Duration::from_secs(10);

async fn fingerprint() -> String {
    host_key(BASTION.0, BASTION.1, LIMIT)
        .await
        .unwrap_or_else(|error| panic!("{error}; start it with docker compose -f docker/compose.yml up -d --wait"))
        .fingerprint
}

fn password(user: &str) -> SshAuth {
    SshAuth::Password(Secret::new(user))
}

fn key(file: &str, passphrase: Option<&str>) -> SshAuth {
    SshAuth::PrivateKey {
        key: ssh_key(file),
        passphrase: passphrase.map(Secret::new),
    }
}

async fn options(user: &str, auth: SshAuth) -> SshOptions {
    SshOptions {
        host: BASTION.0.to_owned(),
        port: BASTION.1,
        user: user.to_owned(),
        auth,
        host_key: fingerprint().await,
        connect_timeout: LIMIT,
    }
}

async fn tunnel(user: &str, auth: SshAuth) -> Arc<Tunnel> {
    Arc::new(Tunnel::new(options(user, auth).await).unwrap())
}

/// `server` as it is reached through `tunnel`.
fn through(server: &TestServer, tunnel: &Arc<Tunnel>) -> ConnectionParams {
    let mut params = server.params.clone();

    params.host = service(server).to_owned();
    params.port = 5432;
    params.tunnel = Some(Arc::clone(tunnel));
    params
}

fn first() -> TestServer {
    servers().remove(0)
}

fn ssh_error<T>(result: Result<T, Error>) -> SshError {
    match result {
        Err(Error::Ssh(error)) => error,
        Err(other) => panic!("expected an SSH error, got {other:?}"),
        Ok(_) => panic!("expected an SSH error"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_server_key_is_read_without_logging_in_and_no_other_is_accepted() {
    let shown = host_key(BASTION.0, BASTION.1, LIMIT).await.unwrap();

    assert_eq!(shown.algorithm, "ssh-ed25519");
    assert!(shown.fingerprint.starts_with("SHA256:"), "{}", shown.fingerprint);

    let mut options = options("tunnel", password("tunnel")).await;

    options.host_key = format!("SHA256:{}", "a".repeat(43));

    let tunnel = Arc::new(Tunnel::new(options).unwrap());
    let server = first();

    assert_eq!(
        ssh_error(connect(&through(&server, &tunnel)).await),
        SshError::HostKeyChanged(shown)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_and_every_kind_of_key_log_in() {
    let server = first();

    for auth in [
        password("tunnel"),
        key("client_ed25519", None),
        key("client_rsa", None),
        key("client_locked", Some("tunnel phrase")),
    ] {
        let tunnel = tunnel("tunnel", auth).await;

        open(&through(&server, &tunnel)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_login_says_what_was_wrong() {
    let server = first();

    for auth in [password("wrong"), key("client_ed25519", None)] {
        // Only `tunnel` has the keys: for the other account it is a key the server doesn't know.
        let user = match auth {
            SshAuth::Password(_) => "tunnel",
            SshAuth::PrivateKey { .. } => "noforward",
        };
        let tunnel = tunnel(user, auth).await;

        assert_eq!(ssh_error(connect(&through(&server, &tunnel)).await), SshError::Rejected);
    }

    for passphrase in [None, Some("wrong")] {
        let tunnel = tunnel("tunnel", key("client_locked", passphrase)).await;
        let error = ssh_error(connect(&through(&server, &tunnel)).await);

        assert!(matches!(error, SshError::UnreadableKey(_)), "{passphrase:?}: {error:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_ssh_server_refuses_is_told_apart() {
    let server = first();
    let forbidden = tunnel("noforward", password("noforward")).await;

    assert_eq!(
        ssh_error(connect(&through(&server, &forbidden)).await),
        SshError::ForwardingDenied
    );

    let allowed = tunnel("tunnel", password("tunnel")).await;

    for (host, port) in [("nowhere.invalid", 5432), ("127.0.0.1", 1)] {
        assert_eq!(
            ssh_error(allowed.stream(host, port).await),
            SshError::TargetUnreachable {
                host: host.to_owned(),
                port
            }
        );
    }

    // The refusals leave the session good for what it can reach.
    open(&through(&server, &allowed)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn connections_share_one_tunnel_on_every_version() {
    for server in servers() {
        let tunnel = tunnel("tunnel", key("client_ed25519", None)).await;
        let params = through(&server, &tunnel);
        let mut together = JoinSet::new();

        for number in 0..6_i32 {
            let params = params.clone();

            together.spawn(async move {
                let client = open(&params).await;
                let row = client.query_one("SELECT $1::int4", &[&number]).await.unwrap();

                (row.get::<_, i32>(0), client.info().version.major())
            });
        }

        let mut answers = together.join_all().await;

        answers.sort_unstable();
        assert_eq!(
            answers.iter().map(|(number, _)| *number).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5]
        );

        let direct = open(&server.params).await.info().version.major();

        assert!(answers.iter().all(|(_, major)| *major == direct), "{}", server.label);

        // A wrong database password is PostgreSQL's refusal, not the tunnel's.
        let mut wrong = params.clone();

        wrong.password = Secret::new("not the password");
        assert_eq!(code(connect(&wrong).await), "28P01", "{}", server.label);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_statement_is_cancelled_through_the_tunnel() {
    for server in servers() {
        let tunnel = tunnel("tunnel", password("tunnel")).await;
        let client = open(&through(&server, &tunnel)).await;
        let canceller = client.canceller();
        let cancel = async {
            sleep(Duration::from_millis(500)).await;
            canceller.cancel().await.unwrap();
        };
        let (result, ()) = tokio::join!(client.batch_execute("SELECT pg_sleep(30)"), cancel);

        assert_eq!(code(result.map_err(Error::from)), "57014", "{}", server.label);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forwarded_port_leads_to_the_server_while_it_is_kept() {
    let server = first();
    let tunnel = tunnel("tunnel", password("tunnel")).await;
    let forward = tunnel.forward(service(&server), 5432).await.unwrap();
    let mut params = server.params.clone();

    params.port = forward.port();

    let client = open(&params).await;

    drop(forward);
    sleep(Duration::from_millis(200)).await;

    assert!(matches!(connect(&params).await, Err(Error::Connect(_) | Error::Db(_))));
    // What was already connected stays so.
    client.query_one("SELECT 1", &[]).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn pg_dump_goes_through_the_tunnel() {
    let tool = dump::locate(std::env::var("PGWEB_PG_DUMP").ok().as_deref())
        .await
        .expect("a pg_dump that can dump the newest server tested; set PGWEB_PG_DUMP");

    for server in servers() {
        let scratch = Scratch::new(&server, "tunnel_dump").await;

        scratch
            .run("CREATE TABLE viajera (id int PRIMARY KEY); INSERT INTO viajera SELECT generate_series(1, 5000)")
            .await;

        let major = scratch.client.info().version.major();
        let tunnel = tunnel("tunnel", key("client_rsa", None)).await;
        let params = through(&server, &tunnel).with_database(&scratch.name);
        let options = Dump {
            contents: Contents::All,
            ..Dump::default()
        };
        let chunks = dump::dump(&tool, &params, major, &options).await.unwrap();
        let script = chunks
            .try_fold(Vec::new(), |mut all, chunk| async move {
                all.extend_from_slice(&chunk);

                Ok(all)
            })
            .await
            .unwrap();

        let script = String::from_utf8(script).unwrap();

        assert!(script.contains("CREATE TABLE public.viajera"), "{}", server.label);
        assert!(script.contains("\n5000\n"), "{}", server.label);

        scratch.finish().await;
    }
}

/// Stands in front of the bastion so that a test can cut its connections, as a router that forgets them does.
struct Relay {
    port: u16,
    links: Arc<Mutex<Vec<AbortHandle>>>,
    accepting: JoinHandle<()>,
}

impl Relay {
    async fn start() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let links = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&links);
        let accepting = tokio::spawn(async move {
            while let Ok((mut near, _)) = listener.accept().await {
                let link = tokio::spawn(async move {
                    let mut far = TcpStream::connect(BASTION).await.unwrap();

                    copy_bidirectional(&mut near, &mut far).await.ok();
                });

                kept.lock().unwrap().push(link.abort_handle());
            }
        });

        Self { port, links, accepting }
    }

    /// Drops every connection open now, and returns how many there were.
    fn cut(&self) -> usize {
        let links = std::mem::take(&mut *self.links.lock().unwrap());

        for link in &links {
            link.abort();
        }

        links.len()
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.accepting.abort();
        self.cut();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dropped_ssh_session_is_opened_again() {
    let server = first();
    let relay = Relay::start().await;
    let mut options = options("tunnel", password("tunnel")).await;

    options.port = relay.port;

    let tunnel = Arc::new(Tunnel::new(options).unwrap());
    let active = ActiveConnection::open(through(&server, &tunnel)).await.unwrap();

    active
        .client(None)
        .await
        .unwrap()
        .query_one("SELECT 1", &[])
        .await
        .unwrap();

    // Everything so far travelled in the one SSH session, and so in one TCP connection.
    assert_eq!(relay.cut(), 1);
    sleep(Duration::from_millis(500)).await;

    active
        .client(None)
        .await
        .unwrap()
        .query_one("SELECT 1", &[])
        .await
        .unwrap();
    assert_eq!(relay.cut(), 1);
}
