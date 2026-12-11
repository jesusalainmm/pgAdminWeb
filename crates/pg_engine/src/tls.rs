//! TLS for the connections. `tokio-postgres` only knows `disable`, `prefer` and `require`, so the
//! libpq modes that verify the server (`verify-ca`, `verify-full`) are done here, in the certificate verifier.

use std::sync::Arc;

use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms, ring};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error as TlsError, RootCertStore, SignatureScheme,
};
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::error::{Error, Result};
use crate::params::{SslMode, SslOptions};

/// How far the certificate the server shows is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verification {
    /// Not checked: the traffic is encrypted but the server could be anyone.
    None,
    /// Must chain to a trusted CA, whatever name it has.
    Chain,
    /// Must chain to a trusted CA and be valid for the host.
    Full,
}

impl Verification {
    fn of(options: &SslOptions) -> Self {
        match options.mode {
            SslMode::VerifyFull => Self::Full,
            SslMode::VerifyCa => Self::Chain,
            // libpq treats `require` with a root certificate as `verify-ca`...
            SslMode::Require if options.ca_pem.is_some() => Self::Chain,
            SslMode::Disable | SslMode::Allow | SslMode::Prefer | SslMode::Require => Self::None,
        }
    }
}

pub fn connector(options: &SslOptions) -> Result<MakeRustlsConnect> {
    Ok(MakeRustlsConnect::new(client_config(options)?))
}

/// rustls deprecated its ring provider because ring has no post-quantum key exchange. PostgreSQL
/// negotiates the classic groups, and aws-lc-rs would need a C toolchain to build on Windows...
#[allow(deprecated)]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(ring::default_provider())
}

fn client_config(options: &SslOptions) -> Result<ClientConfig> {
    let provider = provider();

    let builder = ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .map_err(tls_error)?
        .dangerous()
        .with_custom_certificate_verifier(verifier(options, &provider)?);

    match client_identity(options)? {
        Some((chain, key)) => builder.with_client_auth_cert(chain, key).map_err(tls_error),
        None => Ok(builder.with_no_client_auth()),
    }
}

fn verifier(options: &SslOptions, provider: &Arc<CryptoProvider>) -> Result<Arc<dyn ServerCertVerifier>> {
    let verification = Verification::of(options);

    if verification == Verification::None {
        return Ok(Arc::new(AcceptAnyCertificate {
            algorithms: provider.signature_verification_algorithms,
        }));
    }

    let chain = WebPkiServerVerifier::builder_with_provider(Arc::new(roots(options)?), Arc::clone(provider))
        .build()
        .map_err(|error| Error::Tls(format!("can't build the certificate verifier: {error}")))?;

    Ok(match verification {
        Verification::Full => chain,
        _ => Arc::new(IgnoreHostName { inner: chain }),
    })
}

/// The CA the user gave, or else the public web CAs.
fn roots(options: &SslOptions) -> Result<RootCertStore> {
    let mut store = RootCertStore::empty();

    let Some(pem) = &options.ca_pem else {
        store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        return Ok(store);
    };

    let certificates = CertificateDer::pem_slice_iter(pem.as_bytes())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|error| Error::Tls(format!("the CA certificate isn't valid PEM: {error}")))?;

    if certificates.is_empty() {
        return Err(Error::Tls("the CA certificate has no certificate in it".to_owned()));
    }

    for certificate in certificates {
        store
            .add(certificate)
            .map_err(|error| Error::Tls(format!("the CA certificate can't be used: {error}")))?;
    }

    Ok(store)
}

fn client_identity(options: &SslOptions) -> Result<Option<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>)>> {
    let (certificate, key) = match (&options.client_cert_pem, &options.client_key_pem) {
        (None, None) => return Ok(None),
        (Some(certificate), Some(key)) => (certificate, key),
        _ => {
            return Err(Error::Tls(
                "a client certificate needs its private key, and the key needs its certificate".to_owned(),
            ));
        }
    };

    let chain = CertificateDer::pem_slice_iter(certificate.as_bytes())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|error| Error::Tls(format!("the client certificate isn't valid PEM: {error}")))?;

    if chain.is_empty() {
        return Err(Error::Tls("the client certificate has no certificate in it".to_owned()));
    }

    let key = PrivateKeyDer::from_pem_slice(key.expose().as_bytes())
        .map_err(|error| Error::Tls(format!("the client key isn't a valid PEM private key: {error}")))?;

    Ok(Some((chain, key)))
}

fn tls_error(error: TlsError) -> Error {
    Error::Tls(error.to_string())
}

/// `require` and `prefer`: encrypt, but trust whoever answers. The handshake signature is still checked.
#[derive(Debug)]
struct AcceptAnyCertificate {
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for AcceptAnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, TlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// `verify-ca`: the standard verification, except that a certificate for another name is accepted.
/// rustls checks the chain before the name, so a name mismatch means the chain was already good.
#[derive(Debug)]
struct IgnoreHostName {
    inner: Arc<WebPkiServerVerifier>,
}

impl ServerCertVerifier for IgnoreHostName {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, TlsError> {
        match self
            .inner
            .verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now)
        {
            Err(TlsError::InvalidCertificate(
                CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. },
            )) => Ok(ServerCertVerified::assertion()),
            other => other,
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        self.inner.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        self.inner.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.inner.supported_verify_schemes()
    }
}

#[cfg(test)]
mod tests {
    use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};

    use super::*;
    use crate::secret::Secret;

    struct Authority {
        pem: String,
        issuer: Issuer<'static, KeyPair>,
    }

    fn authority(name: &str) -> Authority {
        let key = KeyPair::generate().unwrap();
        let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.distinguished_name.push(DnType::CommonName, name);
        let certificate = params.self_signed(&key).unwrap();

        Authority {
            pem: certificate.pem(),
            issuer: Issuer::new(params, key),
        }
    }

    fn server_certificate(authority: &Authority, host: &str) -> CertificateDer<'static> {
        let key = KeyPair::generate().unwrap();
        let params = CertificateParams::new(vec![host.to_owned()]).unwrap();

        params.signed_by(&key, &authority.issuer).unwrap().der().clone()
    }

    fn options(mode: SslMode, ca: Option<&Authority>) -> SslOptions {
        SslOptions {
            mode,
            ca_pem: ca.map(|authority| authority.pem.clone()),
            ..SslOptions::default()
        }
    }

    fn check(
        options: &SslOptions,
        certificate: &CertificateDer<'_>,
        host: &'static str,
    ) -> std::result::Result<(), TlsError> {
        let verifier = verifier(options, &provider()).unwrap();

        verifier
            .verify_server_cert(
                certificate,
                &[],
                &ServerName::try_from(host).unwrap(),
                &[],
                UnixTime::now(),
            )
            .map(|_| ())
    }

    #[test]
    fn verify_full_accepts_a_certificate_for_the_host() {
        let ca = authority("Test CA");
        let certificate = server_certificate(&ca, "db.example.com");

        assert!(check(&options(SslMode::VerifyFull, Some(&ca)), &certificate, "db.example.com").is_ok());
    }

    #[test]
    fn verify_full_rejects_a_certificate_for_another_host() {
        let ca = authority("Test CA");
        let certificate = server_certificate(&ca, "db.example.com");

        let error = check(
            &options(SslMode::VerifyFull, Some(&ca)),
            &certificate,
            "evil.example.com",
        )
        .unwrap_err();

        assert!(matches!(
            error,
            TlsError::InvalidCertificate(
                CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. }
            )
        ));
    }

    #[test]
    fn verify_ca_accepts_another_host_when_the_chain_is_good() {
        let ca = authority("Test CA");
        let certificate = server_certificate(&ca, "db.example.com");

        assert!(check(&options(SslMode::VerifyCa, Some(&ca)), &certificate, "10.0.0.5").is_ok());
    }

    #[test]
    fn verify_ca_rejects_a_certificate_from_an_unknown_ca() {
        let trusted = authority("Trusted");
        let rogue = authority("Rogue");
        let certificate = server_certificate(&rogue, "db.example.com");

        let error = check(
            &options(SslMode::VerifyCa, Some(&trusted)),
            &certificate,
            "db.example.com",
        )
        .unwrap_err();

        assert!(matches!(
            error,
            TlsError::InvalidCertificate(CertificateError::UnknownIssuer)
        ));
    }

    #[test]
    fn require_without_a_ca_trusts_any_certificate() {
        let rogue = authority("Rogue");
        let certificate = server_certificate(&rogue, "anything.example");

        assert!(check(&options(SslMode::Require, None), &certificate, "db.example.com").is_ok());
        assert!(check(&options(SslMode::Prefer, None), &certificate, "db.example.com").is_ok());
    }

    #[test]
    fn require_with_a_ca_verifies_the_chain_like_libpq() {
        let trusted = authority("Trusted");
        let rogue = authority("Rogue");

        let good = server_certificate(&trusted, "db.example.com");
        let bad = server_certificate(&rogue, "db.example.com");

        assert!(check(&options(SslMode::Require, Some(&trusted)), &good, "10.0.0.5").is_ok());
        assert!(check(&options(SslMode::Require, Some(&trusted)), &bad, "db.example.com").is_err());
    }

    #[test]
    fn verify_modes_without_a_ca_use_the_public_web_roots() {
        let rogue = authority("Rogue");
        let certificate = server_certificate(&rogue, "db.example.com");

        assert!(check(&options(SslMode::VerifyFull, None), &certificate, "db.example.com").is_err());
    }

    #[test]
    fn a_ca_that_is_not_pem_is_reported() {
        let options = SslOptions {
            mode: SslMode::VerifyCa,
            ca_pem: Some("not a certificate".to_owned()),
            ..SslOptions::default()
        };

        assert!(matches!(client_config(&options), Err(Error::Tls(_))));
    }

    #[test]
    fn a_client_certificate_needs_its_key() {
        let ca = authority("Test CA");
        let options = SslOptions {
            client_cert_pem: Some(ca.pem.clone()),
            ..SslOptions::default()
        };

        assert!(matches!(client_config(&options), Err(Error::Tls(_))));
    }

    #[test]
    fn a_client_identity_is_loaded_from_pem() {
        let ca = authority("Test CA");
        let key = KeyPair::generate().unwrap();
        let params = CertificateParams::new(vec!["certuser".to_owned()]).unwrap();
        let certificate = params.signed_by(&key, &ca.issuer).unwrap();

        let options = SslOptions {
            mode: SslMode::Require,
            client_cert_pem: Some(certificate.pem()),
            client_key_pem: Some(Secret::new(key.serialize_pem())),
            ..SslOptions::default()
        };

        assert!(client_config(&options).is_ok());
    }
}
