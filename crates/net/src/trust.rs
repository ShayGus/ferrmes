//! Which servers TLS trusts: the certificates of the system, and the file in `SSL_CERT_FILE` on top of them.
//! `agent/ssl_verify.py` of Hermes.

use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::SystemTime,
};

use tokio_rustls::rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error, OtherError, RootCertStore,
    SignatureScheme,
    client::{
        WebPkiServerVerifier,
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        verify_server_name,
    },
    crypto::{CryptoProvider, aws_lc_rs, verify_tls12_signature, verify_tls13_signature},
    pki_types::{CertificateDer, ServerName, UnixTime, pem::PemObject},
    server::ParsedCertificate,
};

use super::environment::var;

/// Where the systems keep their certificates: the list of `truststore`, which Hermes uses. `openssl-probe` has another
/// order, and gives the file of `SSL_CERT_FILE` instead of the one of the system.
const FILES: [&str; 6] = [
    "/etc/ssl/cert.pem",
    "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
    "/etc/pki/tls/cert.pem",
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/ssl/ca-bundle.pem",
    "/usr/lib/ssl/cert.pem",
];
const FOLDER: &str = "/etc/ssl/certs";

/// Whom a client trusts, and how it starts TLS.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Trust {
    /// Only the certificates of this file count, and not those of the system.
    pub only: Option<PathBuf>,
    /// Also trust the certificates of these files.
    pub also: Vec<PathBuf>,
    /// Offer only the key exchange X25519. Some networks break the larger one (`tls_classic_key_exchange` of Hermes).
    pub classic: bool,
    /// Talk to any server, also to one that is not who it says. Only for a server that the person chose this for.
    pub accepts_any: bool,
}

type Known = (Trust, Vec<(PathBuf, Option<SystemTime>)>, Arc<ClientConfig>);

/// To read the certificates takes some milliseconds, so each kind of trust has one configuration.
static KNOWN: Mutex<Vec<Known>> = Mutex::new(Vec::new());

impl Trust {
    /// The configuration for `rustls`. The first time, this reads the certificates of the system.
    pub fn config(&self) -> Result<Arc<ClientConfig>, Error> {
        let files: Vec<_> = self
            .files()
            .into_iter()
            .map(|file| {
                let changed = fs::metadata(&file).and_then(|about| about.modified()).ok();
                (file, changed)
            })
            .collect();
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((.., config)) = known
            .iter()
            .find(|(trust, of, _)| trust == self && *of == files)
        {
            return Ok(Arc::clone(config));
        }
        let config = Arc::new(self.read(files.iter().map(|(file, _)| file.as_path()))?);
        known.retain(|(trust, ..)| trust != self);
        known.push((self.clone(), files, Arc::clone(&config)));
        Ok(config)
    }

    /// The files with the certificates that count.
    pub fn files(&self) -> Vec<PathBuf> {
        if self.accepts_any {
            return Vec::new();
        }
        if let Some(only) = &self.only {
            return [only].into_iter().chain(&self.also).cloned().collect();
        }
        let mut files: Vec<PathBuf> = match FILES.iter().map(Path::new).find(|file| file.is_file())
        {
            Some(file) => vec![file.to_owned()],
            None => in_folder(Path::new(FOLDER)),
        };
        if let Some(folders) = var("SSL_CERT_DIR") {
            files.extend(env::split_paths(&folders).flat_map(|folder| in_folder(&folder)));
        }
        let more = var("SSL_CERT_FILE").unwrap_or_default();
        files.extend(Some(PathBuf::from(more.trim())).filter(|file| file.is_file()));
        files.extend_from_slice(&self.also);
        files
    }

    fn provider(&self) -> CryptoProvider {
        let mut provider = aws_lc_rs::default_provider();
        if self.classic {
            provider.kx_groups = vec![aws_lc_rs::kx_group::X25519];
        }
        provider
    }

    fn read<'a>(&self, files: impl Iterator<Item = &'a Path>) -> Result<ClientConfig, Error> {
        if self.accepts_any {
            let provider = Arc::new(self.provider());
            let builder = ClientConfig::builder_with_provider(Arc::clone(&provider))
                .with_safe_default_protocol_versions()?;
            let checks = Arc::new(NoChecks(provider));
            return Ok(builder
                .dangerous()
                .with_custom_certificate_verifier(checks)
                .with_no_client_auth());
        }
        let mut trusted = Vec::new();
        for file in files {
            match CertificateDer::pem_file_iter(file) {
                Ok(found) => trusted.extend(found.filter_map(Result::ok)),
                Err(error) => tracing::warn!(
                    "Cannot read the certificates in {}: {error}",
                    file.display()
                ),
            }
        }
        let provider = Arc::new(self.provider());
        let mut roots = RootCertStore::empty();
        roots.add_parsable_certificates(trusted.iter().cloned());
        let builder = ClientConfig::builder_with_provider(Arc::clone(&provider))
            .with_safe_default_protocol_versions()?;
        if roots.is_empty() {
            return Ok(builder.with_root_certificates(roots).with_no_client_auth());
        }
        let usual = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider).build();
        let usual = usual.map_err(|error| Error::General(error.to_string()))?;
        let checks = Arc::new(Checks { usual, trusted });
        Ok(builder
            .dangerous()
            .with_custom_certificate_verifier(checks)
            .with_no_client_auth())
    }
}

/// The checks of `rustls`, with one thing that OpenSSL allows and `rustls` does not: a server can use a certificate that
/// is itself in the list of the trusted ones, also when it is one for signing others. Own servers often have such a one.
#[derive(Debug)]
struct Checks {
    usual: Arc<WebPkiServerVerifier>,
    trusted: Vec<CertificateDer<'static>>,
}

impl ServerCertVerifier for Checks {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        others: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let checked = self
            .usual
            .verify_server_cert(certificate, others, name, ocsp, now);
        match &checked {
            // `rustls` looks at the dates before it says this.
            Err(Error::InvalidCertificate(CertificateError::Other(why)))
                if is_for_signing(why) && self.trusted.contains(certificate) =>
            {
                verify_server_name(&ParsedCertificate::try_from(certificate)?, name)?;
                Ok(ServerCertVerified::assertion())
            }
            _ => checked,
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.usual
            .verify_tls12_signature(message, certificate, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.usual
            .verify_tls13_signature(message, certificate, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.usual.supported_verify_schemes()
    }
}

/// `verify=False`: the connection is secret, but nobody knows to whom it goes.
#[derive(Debug)]
struct NoChecks(Arc<CryptoProvider>);

impl ServerCertVerifier for NoChecks {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(
            message,
            certificate,
            signature,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(
            message,
            certificate,
            signature,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// The server uses a certificate that is for signing others.
pub(super) fn is_for_signing(why: &OtherError) -> bool {
    why.to_string().contains("CaUsedAsEndEntity")
}

fn in_folder(folder: &Path) -> Vec<PathBuf> {
    let files = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok);
    let mut files: Vec<_> = files
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    files
}
