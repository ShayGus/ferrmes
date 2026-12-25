//! Diagnostics for the channel clients that use Python's SSL context in
//! Hermes. The platform verifier owns every acceptance and rejection.
//! Observe the chain on rejection because rustls reports the same
//! `UnknownIssuer` for an untrusted leaf and a missing issuer.

#[cfg(test)]
mod tests;

use std::{
    io,
    net::IpAddr,
    sync::{Arc, OnceLock},
};

use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, DistinguishedName, Error, NamedGroup,
    SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::aws_lc_rs,
    pki_types::{CertificateDer, ServerName, UnixTime},
};
use rustls_platform_verifier::Verifier;
use tokio::{sync::OnceCell, task::spawn_blocking};
use tokio_rustls::TlsConnector;

pub(crate) fn verification_failed(reason: &str) -> String {
    // The location is part of the message on the pinned Python 3.14.7.
    format!("[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: {reason} (_ssl.c:1082)")
}

pub(crate) fn name_mismatch(host: &str) -> String {
    let kind = if host.parse::<IpAddr>().is_ok() {
        "IP address"
    } else {
        "Hostname"
    };
    verification_failed(&format!(
        "{kind} mismatch, certificate is not valid for '{host}'."
    ))
}

fn self_issued(cert: &CertificateDer<'_>) -> bool {
    webpki::EndEntityCert::try_from(cert).is_ok_and(|parsed| parsed.subject() == parsed.issuer())
}

/// The same verification failure has different wording in Python and Node.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    SelfSigned,
    SelfSignedChain,
    MissingIssuer,
    Expired,
    NotYetValid,
    NameMismatch(String),
    Revoked,
    BadSignature,
    UnhandledCriticalExtension,
    InvalidPurpose,
    Other,
}

impl Problem {
    fn from_rejection(
        reason: &CertificateError,
        leaf: &CertificateDer<'_>,
        chain: &[CertificateDer<'_>],
        name: &ServerName<'_>,
    ) -> Self {
        use CertificateError as Cause;
        match reason {
            Cause::UnknownIssuer if self_issued(leaf) => Self::SelfSigned,
            Cause::UnknownIssuer if chain.iter().any(self_issued) => Self::SelfSignedChain,
            Cause::UnknownIssuer => Self::MissingIssuer,
            Cause::Expired | Cause::ExpiredContext { .. } => Self::Expired,
            Cause::NotValidYet | Cause::NotValidYetContext { .. } => Self::NotYetValid,
            Cause::NotValidForName | Cause::NotValidForNameContext { .. } => {
                Self::NameMismatch(name.to_str().into_owned())
            }
            Cause::Revoked => Self::Revoked,
            Cause::BadSignature => Self::BadSignature,
            Cause::UnhandledCriticalExtension => Self::UnhandledCriticalExtension,
            Cause::InvalidPurpose | Cause::InvalidPurposeContext { .. } => Self::InvalidPurpose,
            // rustls-platform-verifier 0.7 replaces InvalidPurpose with a
            // private EkuError. Its Display string is the public distinction.
            Cause::Other(error) if error.to_string() == "certificate had invalid extensions" => {
                Self::InvalidPurpose
            }
            Cause::Other(error)
                if matches!(
                    error.0.downcast_ref::<webpki::Error>(),
                    Some(webpki::Error::UnsupportedCriticalExtension)
                ) =>
            {
                Self::UnhandledCriticalExtension
            }
            _ => Self::Other,
        }
    }

    fn python(&self) -> String {
        verification_failed(match self {
            Self::SelfSigned => "self-signed certificate",
            Self::SelfSignedChain => "self-signed certificate in certificate chain",
            Self::MissingIssuer => "unable to get local issuer certificate",
            Self::Expired => "certificate has expired",
            Self::NotYetValid => "certificate is not yet valid",
            Self::NameMismatch(host) => return name_mismatch(host),
            Self::Revoked => "certificate revoked",
            Self::BadSignature => "certificate signature failure",
            Self::UnhandledCriticalExtension => "unhandled critical extension",
            Self::InvalidPurpose => "unsuitable certificate purpose",
            Self::Other => {
                return "[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed (_ssl.c:1082)"
                    .to_owned();
            }
        })
    }
}

/// One handshake. Never reuse
/// failure details across independent connections or retries.
#[derive(Debug, Default, Clone)]
pub(crate) struct Report(Arc<OnceLock<Problem>>);

tokio::task_local! {
    // Rustls ties resumption to the verifier's identity. Keep that verifier
    // stable while the task polling a handshake owns its diagnostics.
    static HANDSHAKE: Report;
}

impl Report {
    pub(crate) async fn scope<F: Future>(&self, handshake: F) -> F::Output {
        HANDSHAKE.scope(self.clone(), handshake).await
    }

    pub(crate) fn problem(&self) -> Option<&Problem> {
        self.0.get()
    }

    pub(crate) fn diagnostic(&self) -> Option<String> {
        self.problem().map(Problem::python)
    }
}

#[derive(Debug)]
struct Observed {
    platform: Arc<dyn ServerCertVerifier>,
}

/// Keep the caller's verifier, roots, and validation results. Only a failed
/// verification populates the report, without saving the certificate bytes.
pub(crate) fn observe(config: &mut ClientConfig, verifier: Arc<dyn ServerCertVerifier>) {
    let observer = Observed { platform: verifier };
    config
        .dangerous()
        .set_certificate_verifier(Arc::new(observer));
}

impl ServerCertVerifier for Observed {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        chain: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        self.platform
            .verify_server_cert(leaf, chain, name, ocsp, now)
            .inspect_err(|error| {
                if let Error::InvalidCertificate(reason) = error
                    && let Ok(report) = HANDSHAKE.try_with(Clone::clone)
                {
                    report
                        .0
                        .get_or_init(|| Problem::from_rejection(reason, leaf, chain, name));
                }
            })
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.platform
            .verify_tls12_signature(message, cert, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.platform
            .verify_tls13_signature(message, cert, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.platform.supported_verify_schemes()
    }

    fn requires_raw_public_keys(&self) -> bool {
        self.platform.requires_raw_public_keys()
    }

    fn root_hint_subjects(&self) -> Option<&[DistinguishedName]> {
        self.platform.root_hint_subjects()
    }
}

fn settings(classic: bool) -> Result<TlsConnector, Error> {
    let mut provider = aws_lc_rs::default_provider();
    if classic {
        provider
            .kx_groups
            .retain(|group| group.name() == NamedGroup::X25519);
    }
    let provider = Arc::new(provider);
    let verifier = Verifier::new(Arc::clone(&provider))?;
    let observer = Observed {
        platform: Arc::new(verifier),
    };
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(observer))
        .with_no_client_auth();
    Ok(TlsConnector::from(Arc::new(config)))
}

pub(crate) async fn connector(classic: bool) -> io::Result<TlsConnector> {
    static USUAL: OnceCell<TlsConnector> = OnceCell::const_new();
    static CLASSIC: OnceCell<TlsConnector> = OnceCell::const_new();
    let cell = if classic { &CLASSIC } else { &USUAL };
    let connector = cell
        .get_or_try_init(|| async move {
            spawn_blocking(move || settings(classic))
                .await?
                .map_err(io::Error::other)
        })
        .await?;
    Ok(connector.clone())
}
