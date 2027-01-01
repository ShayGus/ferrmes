//! A self-signed loopback peer shared by channel tests.

use std::sync::LazyLock;

use openssl::{
    asn1::{Asn1Integer, Asn1Time},
    bn::BigNum,
    hash::MessageDigest,
    pkey::PKey,
    rsa::Rsa,
    x509::{X509, X509NameBuilder, extension::SubjectAlternativeName},
};
use tokio_native_tls::{TlsAcceptor, native_tls};

pub(crate) static SELF_SIGNED: LazyLock<TlsAcceptor> = LazyLock::new(|| SERVER.0.clone());
pub(crate) static CERTIFICATE: LazyLock<native_tls::Certificate> =
    LazyLock::new(|| SERVER.1.clone());

// Match channel_tls.py. A client that explicitly trusts this certificate
// must still reject it for a connection to the loopback IP address.
static SERVER: LazyLock<(TlsAcceptor, native_tls::Certificate)> =
    LazyLock::new(|| self_signed("localhost"));

/// A new certificate for this host, and a server that shows it.
pub(crate) fn self_signed(host: &str) -> (TlsAcceptor, native_tls::Certificate) {
    let key = PKey::from_rsa(Rsa::generate(2048).unwrap()).unwrap();
    let mut name = X509NameBuilder::new().unwrap();
    name.append_entry_by_text("CN", host).unwrap();
    let name = name.build();
    let mut cert = X509::builder().unwrap();
    cert.set_version(2).unwrap();
    cert.set_subject_name(&name).unwrap();
    cert.set_issuer_name(&name).unwrap();
    cert.set_serial_number(&Asn1Integer::from_bn(&BigNum::from_u32(1).unwrap()).unwrap())
        .unwrap();
    cert.set_not_before(&Asn1Time::days_from_now(0).unwrap())
        .unwrap();
    cert.set_not_after(&Asn1Time::days_from_now(1).unwrap())
        .unwrap();
    cert.set_pubkey(&key).unwrap();
    let names = SubjectAlternativeName::new()
        .dns(host)
        .build(&cert.x509v3_context(None, None))
        .unwrap();
    cert.append_extension(names).unwrap();
    cert.sign(&key, MessageDigest::sha256()).unwrap();
    let public = cert.build().to_pem().unwrap();
    let identity =
        native_tls::Identity::from_pkcs8(&public, &key.private_key_to_pem_pkcs8().unwrap())
            .unwrap();
    (
        native_tls::TlsAcceptor::new(identity).unwrap().into(),
        native_tls::Certificate::from_pem(&public).unwrap(),
    )
}
