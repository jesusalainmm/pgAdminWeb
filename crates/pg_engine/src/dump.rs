//! Full dumps with PostgreSQL's own `pg_dump` and `pg_dumpall`, streamed as they write.
//!
//! The program gets the connection from the command line and the password from a file only it is told about, and
//! nothing of the server's own user: no `PG*` variables, `~/.pgpass`, client certificate or Kerberos ticket, which
//! would let a person connect as the account the web server runs as.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use bytes::{Bytes, BytesMut};
use tempfile::TempDir;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::sync::mpsc::{Sender, channel};

use crate::error::{Error, Result};
use crate::export::{Chunks, received};
use crate::params::{ConnectionParams, SslMode};
use crate::quoting::quote_ident;
use crate::tunnel::Forward;

const CHUNK: usize = 64 * 1024;
/// The end of what the program says on failing, which is where it says why.
const KEPT_ERROR: usize = 4 * 1024;

#[derive(Debug, Clone)]
pub struct Tool {
    pub pg_dump: PathBuf,
    pub major: u32,
}

impl Tool {
    fn pg_dumpall(&self) -> PathBuf {
        self.pg_dump.with_file_name(program("pg_dumpall"))
    }

    /// `pg_dump` refuses servers newer than itself: said here, before trying.
    pub fn check(&self, server_major: u32) -> Result<()> {
        if server_major > self.major {
            return Err(Error::Invalid(format!(
                "pg_dump {} no puede volcar un servidor PostgreSQL {server_major}: indica uno más nuevo en \
                 PGWEB_PG_DUMP.",
                self.major
            )));
        }

        Ok(())
    }
}

fn program(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// The `pg_dump` to run: the configured one (the program or its folder), or else the one on `PATH`, or else the newest
/// of the usual install folders. A configured one that doesn't run is an error, not a reason to use another.
pub async fn locate(configured: Option<&str>) -> Result<Tool> {
    if let Some(configured) = configured.map(str::trim).filter(|path| !path.is_empty()) {
        let mut path = PathBuf::from(configured);

        if path.is_dir() {
            path.push(program("pg_dump"));
        }

        return version(&path)
            .await
            .ok_or_else(|| Error::Invalid("PGWEB_PG_DUMP no apunta a un pg_dump que funcione.".to_owned()));
    }

    if let Some(tool) = version(Path::new(&program("pg_dump"))).await {
        return Ok(tool);
    }

    let mut newest: Option<Tool> = None;

    for path in installed().await {
        if let Some(tool) = version(&path).await
            && newest.as_ref().is_none_or(|known| tool.major > known.major)
        {
            newest = Some(tool);
        }
    }

    newest.ok_or_else(|| {
        Error::Invalid("No se encontró pg_dump: instálalo o indica su ruta en PGWEB_PG_DUMP.".to_owned())
    })
}

/// Where installers put PostgreSQL's programs when they don't add them to `PATH`.
async fn installed() -> Vec<PathBuf> {
    let roots: &[&str] = if cfg!(windows) {
        &["C:\\Program Files\\PostgreSQL"]
    } else {
        &["/usr/lib/postgresql", "/usr/pgsql", "/opt/homebrew/opt"]
    };
    let mut found = Vec::new();

    for root in roots {
        let Ok(mut entries) = tokio::fs::read_dir(root).await else {
            continue;
        };

        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path().join("bin").join(program("pg_dump"));

            if tokio::fs::try_exists(&path).await.unwrap_or(false) {
                found.push(path);
            }
        }
    }

    found
}

async fn version(path: &Path) -> Option<Tool> {
    let output = quiet(Command::new(path).arg("--version")).output().await.ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    // `pg_dump (PostgreSQL) 19.0`, `17beta1` or `17.2 (Debian 17.2-1)`.
    let major = text
        .split_once(')')?
        .1
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()?;

    output.status.success().then(|| Tool {
        pg_dump: path.to_owned(),
        major,
    })
}

/// No console window of its own on Windows, and killed with whatever is running it.
fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);

    command.stdin(Stdio::null()).kill_on_drop(true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Contents {
    #[default]
    All,
    Schema,
    Data,
}

#[derive(Debug, Clone, Default)]
pub struct Dump {
    /// `pg_restore`'s compressed format instead of a SQL script.
    pub custom: bool,
    pub contents: Contents,
    /// `DROP … IF EXISTS` before each object, only in a script that creates them.
    pub clean: bool,
    pub owners: bool,
    pub privileges: bool,
    /// `INSERT` statements instead of `COPY` blocks: slower, but any tool reads them.
    pub inserts: bool,
    /// Only this schema.
    pub schema: Option<String>,
    /// Only this table or view, with its partitions.
    pub table: Option<(String, String)>,
}

impl Dump {
    fn arguments(&self, major: u32) -> Result<Vec<String>> {
        let mut arguments = vec![format!("--format={}", if self.custom { "custom" } else { "plain" })];
        let mut flag = |set: bool, name: &str| {
            if set {
                arguments.push(name.to_owned());
            }
        };

        flag(self.contents == Contents::Schema, "--schema-only");
        flag(self.contents == Contents::Data, "--data-only");
        flag(self.clean && !self.custom && self.contents != Contents::Data, "--clean");
        flag(
            self.clean && !self.custom && self.contents != Contents::Data,
            "--if-exists",
        );
        flag(!self.owners, "--no-owner");
        flag(!self.privileges, "--no-privileges");
        flag(self.inserts, "--inserts");

        // The names are patterns to `pg_dump`: quoted, they stand for themselves.
        if let Some(schema) = &self.schema {
            arguments.push(format!("--schema={}", quote_ident(schema)?));
        }

        if let Some((schema, table)) = &self.table {
            let option = if major >= 16 { "--table-and-children" } else { "--table" };

            arguments.push(format!("{option}={}.{}", quote_ident(schema)?, quote_ident(table)?));
        }

        Ok(arguments)
    }
}

/// A dump of the database `params` names.
pub async fn dump(tool: &Tool, params: &ConnectionParams, server_major: u32, dump: &Dump) -> Result<Chunks> {
    tool.check(server_major)?;
    run(
        &tool.pg_dump,
        tool.major,
        params,
        dump.arguments(tool.major)?,
        !dump.custom,
    )
    .await
}

/// The roles and tablespaces of the server, which belong to no database. Without passwords: their hashes are only for
/// superusers to read, and have no place in a file.
pub async fn globals(tool: &Tool, params: &ConnectionParams, server_major: u32) -> Result<Chunks> {
    tool.check(server_major)?;

    let arguments = vec!["--globals-only".to_owned(), "--no-role-passwords".to_owned()];

    run(&tool.pg_dumpall(), tool.major, params, arguments, true).await
}

/// `script` says that the output is text, not `pg_dump`'s own binary format.
async fn run(
    path: &Path,
    major: u32,
    params: &ConnectionParams,
    arguments: Vec<String>,
    script: bool,
) -> Result<Chunks> {
    let files = Files::write(params).map_err(|error| failed(&format!("no se pudo preparar: {error}")))?;
    // The program can only dial TCP, so through a tunnel it needs a port of its own.
    let forward = match &params.tunnel {
        Some(tunnel) => Some(tunnel.forward(&params.host, params.port).await?),
        None => None,
    };
    let mut command = Command::new(path);

    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().to_ascii_uppercase().starts_with("PG") {
            command.env_remove(&name);
        }
    }

    match &files.passfile {
        Some(passfile) => command.env("PGPASSFILE", passfile),
        None => command.env("PGPASSWORD", params.password.expose()),
    };

    command
        .arg(format!(
            "--dbname={}",
            files.conninfo(params, major, forward.as_ref().map(Forward::port))
        ))
        .arg("--no-password")
        .arg("--encoding=UTF8")
        .args(arguments)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = quiet(&mut command)
        .spawn()
        .map_err(|error| failed(&format!("no se pudo ejecutar: {error}")))?;
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(failed("no se pudo leer su salida"));
    };
    let (sender, receiver) = channel(4);
    let password = params.password.clone();

    tokio::spawn(async move {
        // Read alongside the output: a program that fills this pipe would stop writing the other.
        let errors = tokio::spawn(tail(stderr));
        let outcome = tokio::select! {
            outcome = copy(stdout, &sender, script, forward) => outcome,
            // Nobody is taking the chunks any more: dropping the child kills it.
            () = sender.closed() => return,
        };
        let status = child.wait().await;
        let said = errors.await.unwrap_or_default();

        let error = match (outcome, status) {
            (Ok(()), Ok(status)) if status.success() => None,
            (Ok(()), _) => Some(failed(&password.redact(&said))),
            (Err(error), _) => Some(failed(&error.to_string())),
        };

        if let Some(error) = error {
            sender.send(Err(error)).await.ok();
        }

        // The password and certificate files live as long as the program.
        drop(files);
    });

    received(receiver).await
}

fn failed(reason: &str) -> Error {
    let reason = reason.trim();

    Error::Invalid(format!(
        "pg_dump falló: {}",
        if reason.is_empty() { "sin más detalles" } else { reason }
    ))
}

async fn copy(
    mut output: impl AsyncRead + Unpin,
    sender: &Sender<Result<Bytes>>,
    script: bool,
    mut forward: Option<Forward>,
) -> std::io::Result<()> {
    let mut buffer = BytesMut::with_capacity(CHUNK);
    let mut endings = LineEndings::default();

    loop {
        let ended = output.read_buf(&mut buffer).await? == 0;

        // A program that writes is already connected: the port can close, so nothing else gets to use it.
        if !ended {
            forward.take();
        }

        // Nothing has been sent yet when a dump fails before writing: the failure is then the first thing to arrive.
        if buffer.len() >= CHUNK || (ended && !buffer.is_empty()) {
            let chunk = buffer.split().freeze();
            let chunk = if script { endings.restore(chunk) } else { chunk };

            sender.send(Ok(chunk)).await.ok();
            buffer.reserve(CHUNK);
        }

        if ended {
            break;
        }
    }

    if endings.held {
        sender.send(Ok(Bytes::from_static(b"\r"))).await.ok();
    }

    Ok(())
}

/// On Windows these programs write their standard output in text mode: every line feed arrives as CR LF, those of the
/// data included, so that a CR LF in a value arrives as CR CR LF. Taking one CR from before each line feed gives back
/// exactly what was written.
#[derive(Default)]
struct LineEndings {
    /// Told by the first line, which the program writes itself.
    translated: Option<bool>,
    /// A CR that ended a chunk, kept until what follows it is known.
    held: bool,
}

impl LineEndings {
    fn restore(&mut self, chunk: Bytes) -> Bytes {
        let translated = *self.translated.get_or_insert_with(|| {
            chunk
                .iter()
                .position(|byte| *byte == b'\n')
                .is_some_and(|end| end > 0 && chunk[end - 1] == b'\r')
        });

        if !translated {
            return chunk;
        }

        let mut restored = Vec::with_capacity(chunk.len() + 1);

        for &byte in &chunk {
            if self.held && byte != b'\n' {
                restored.push(b'\r');
            }

            self.held = byte == b'\r';

            if !self.held {
                restored.push(byte);
            }
        }

        restored.into()
    }
}

async fn tail(mut errors: impl AsyncRead + Unpin) -> String {
    let mut kept = Vec::new();
    let mut piece = [0; 1024];

    while let Ok(read @ 1..) = errors.read(&mut piece).await {
        kept.extend_from_slice(&piece[..read]);

        if kept.len() > KEPT_ERROR {
            kept.drain(..kept.len() - KEPT_ERROR);
        }
    }

    String::from_utf8_lossy(&kept).into_owned()
}

/// The files the program reads, in a folder of their own that goes when this is dropped.
struct Files {
    folder: TempDir,
    passfile: Option<PathBuf>,
}

impl Files {
    fn write(params: &ConnectionParams) -> std::io::Result<Self> {
        let folder = tempfile::Builder::new().prefix("pgweb-dump-").tempdir()?;
        let password = params.password.expose();
        let mut files = Self { folder, passfile: None };

        // A password file has one password a line.
        if !password.contains(['\n', '\r']) {
            let escaped = password.replace('\\', "\\\\").replace(':', "\\:");

            files.passfile = Some(files.put("pgpass", &format!("*:*:*:*:{escaped}\n"))?);
        }

        if let Some(ca) = &params.ssl.ca_pem {
            files.put("root.crt", ca)?;
        }

        if let Some(certificate) = &params.ssl.client_cert_pem {
            files.put("client.crt", certificate)?;
        }

        if let Some(key) = &params.ssl.client_key_pem {
            files.put("client.key", key.expose())?;
        }

        Ok(files)
    }

    fn put(&self, name: &str, contents: &str) -> std::io::Result<PathBuf> {
        let path = self.folder.path().join(name);

        std::fs::write(&path, contents)?;

        // libpq refuses a key or a password file that others can read.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        }

        Ok(path)
    }

    /// The connection as `--dbname` takes it, which keeps a database named `host=…` from being read as one.
    fn conninfo(&self, params: &ConnectionParams, major: u32, forwarded: Option<u16>) -> String {
        let quoted = |value: &str| format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"));
        let file = |name: &str| quoted(&self.folder.path().join(name).to_string_lossy());
        let mut parts = vec![
            // With a forwarded port `host` still names the server, which is what its certificate is checked against.
            format!("host={}", quoted(&params.host)),
            format!("port={}", forwarded.unwrap_or(params.port)),
            format!("user={}", quoted(&params.user)),
            format!("dbname={}", quoted(&params.dbname)),
            format!("sslmode={}", params.ssl.mode.as_str()),
            format!("connect_timeout={}", params.connect_timeout.as_secs().max(2)),
            format!("application_name={}", quoted(&params.application_name)),
        ];

        if params.ssl.ca_pem.is_some() {
            parts.push(format!("sslrootcert={}", file("root.crt")));
        } else if matches!(params.ssl.mode, SslMode::VerifyCa | SslMode::VerifyFull) && major >= 16 {
            // The public authorities, as the app's own connections trust them; libpq then checks the name too.
            parts.push("sslrootcert=system".to_owned());
        }

        if params.ssl.client_cert_pem.is_some() {
            parts.push(format!("sslcert={}", file("client.crt")));
            parts.push(format!("sslkey={}", file("client.key")));
        }

        if major >= 16 {
            if params.ssl.client_cert_pem.is_none() {
                parts.push("sslcertmode=disable".to_owned());
            }

            parts.push("require_auth=scram-sha-256,md5,password,none".to_owned());
        }

        parts.push("gssencmode=disable".to_owned());

        if forwarded.is_some() {
            parts.push("hostaddr=127.0.0.1".to_owned());
        }

        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_stays_a_name_in_the_connection_string() {
        let mut params = ConnectionParams::new("db.local", 5432, "o'brien", "a:b\\c");

        params.dbname = "host=evil.example dbname=x' sslmode=disable".to_owned();

        let files = Files::write(&params).unwrap();
        let conninfo = files.conninfo(&params, 17, None);

        assert!(conninfo.contains(r"user='o\'brien'"), "{conninfo}");
        assert!(
            conninfo.contains(r"dbname='host=evil.example dbname=x\' sslmode=disable'"),
            "{conninfo}"
        );
        assert_eq!(
            std::fs::read_to_string(files.passfile.as_ref().unwrap()).unwrap(),
            "*:*:*:*:a\\:b\\\\c\n"
        );
        assert!(!conninfo.contains("hostaddr"), "{conninfo}");

        // Through a tunnel the name is kept for the certificate and the address is this machine's.
        let tunnelled = files.conninfo(&params, 17, Some(40123));

        assert!(tunnelled.contains("host='db.local' port=40123 "), "{tunnelled}");
        assert!(tunnelled.ends_with(" hostaddr=127.0.0.1"), "{tunnelled}");
    }

    #[test]
    fn translated_line_ends_are_given_back_as_they_were() {
        let mut endings = LineEndings::default();
        // A CR LF of the data, split between chunks, and a CR on its own.
        let chunks: [&[u8]; 4] = [b"--\r\n'a\r", b"\r\nb\r", b"c\r", b"\n'\r\n"];
        let restored: Vec<u8> = chunks
            .iter()
            .flat_map(|chunk| endings.restore(Bytes::from_static(chunk)))
            .collect();

        assert_eq!(restored, b"--\n'a\r\nb\rc\n'\n");

        let untouched = Bytes::from_static(b"--\n'a\r\n'\n");

        assert_eq!(LineEndings::default().restore(untouched.clone()), untouched);
    }

    #[test]
    fn options_become_arguments_that_make_sense_together() {
        let dump = Dump {
            contents: Contents::Data,
            clean: true,
            table: Some(("Ventas".to_owned(), "a\"b".to_owned())),
            ..Dump::default()
        };

        assert_eq!(
            dump.arguments(19).unwrap(),
            [
                "--format=plain",
                "--data-only",
                "--no-owner",
                "--no-privileges",
                "--table-and-children=\"Ventas\".\"a\"\"b\"",
            ]
        );
    }
}
