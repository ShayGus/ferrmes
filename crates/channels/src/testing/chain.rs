//! Ephemeral public chains matching the peers in `test-kit/channel_tls.py`.
use std::sync::LazyLock;

use openssl::{
    asn1::{Asn1Integer, Asn1Object, Asn1OctetString, Asn1Time},
    bn::BigNum,
    ec::{EcGroup, EcKey},
    hash::MessageDigest,
    nid::Nid,
    pkey::{PKey, Private},
    x509::{
        X509, X509Builder, X509Extension, X509NameBuilder,
        extension::{BasicConstraints, ExtendedKeyUsage, KeyUsage, SubjectAlternativeName},
    },
};
use rustls::pki_types::{CertificateDer, UnixTime};

use super::tls::CERTIFICATE;

type Der = CertificateDer<'static>;

fn key() -> PKey<Private> {
    let group = EcGroup::from_curve_name(Nid::X9_62_PRIME256V1).unwrap();
    PKey::from_ec_key(EcKey::generate(&group).unwrap()).unwrap()
}

fn certificate(common_name: &str, serial: u32, start: i64, end: i64) -> X509Builder {
    let mut subject = X509NameBuilder::new().unwrap();
    subject.append_entry_by_text("CN", common_name).unwrap();
    let mut cert = X509::builder().unwrap();
    cert.set_version(2).unwrap();
    let subject = subject.build();
    cert.set_subject_name(&subject).unwrap();
    cert.set_issuer_name(&subject).unwrap();
    cert.set_serial_number(&Asn1Integer::from_bn(&BigNum::from_u32(serial).unwrap()).unwrap())
        .unwrap();
    let now = i64::try_from(UnixTime::now().as_secs()).unwrap();
    let day = |offset| Asn1Time::from_unix(now + offset * 86_400).unwrap();
    cert.set_not_before(&day(start)).unwrap();
    cert.set_not_after(&day(end)).unwrap();
    cert
}

fn authority(name: &str) -> (X509, PKey<Private>) {
    let signer = key();
    let mut cert = certificate(name, 1, -5, 5);
    cert.set_pubkey(&signer).unwrap();
    let subject = cert.x509v3_context(None, None);
    let identifier = openssl::x509::extension::SubjectKeyIdentifier::new()
        .build(&subject)
        .unwrap();
    cert.append_extension(identifier).unwrap();
    cert.append_extension(
        BasicConstraints::new()
            .critical()
            .ca()
            .pathlen(0)
            .build()
            .unwrap(),
    )
    .unwrap();
    cert.append_extension(
        KeyUsage::new()
            .critical()
            .key_cert_sign()
            .crl_sign()
            .build()
            .unwrap(),
    )
    .unwrap();
    cert.sign(&signer, MessageDigest::sha256()).unwrap();
    (cert.build(), signer)
}

/// The endpoint, any certificates sent alongside it, and the test's trusted root.
pub(crate) fn chain(case: &str) -> (Der, Vec<Der>, Der) {
    static TRUSTED: LazyLock<(X509, PKey<Private>)> = LazyLock::new(|| authority("Local root"));
    static OTHER: LazyLock<(X509, PKey<Private>)> = LazyLock::new(|| authority("Other root"));
    let trust = Der::from(TRUSTED.0.to_der().unwrap());
    if case == "self_signed" {
        return (CERTIFICATE.to_der().unwrap().into(), vec![], trust);
    }
    let (issuer, signer) = match case {
        "chain" | "missing_issuer" => &*OTHER,
        "expired" | "future" | "hostname" | "dns_mismatch" | "bad_purpose" | "bad_signature"
        | "critical_extension" | "valid" => &*TRUSTED,
        _ => panic!("unknown chain {case}"),
    };
    let start = if case == "future" { 1 } else { -2 };
    let end = if case == "expired" { -1 } else { 2 };
    let mut leaf = certificate("localhost", 2, start, end);
    let endpoint = key();
    leaf.set_pubkey(&endpoint).unwrap();
    leaf.set_issuer_name(issuer.subject_name()).unwrap();
    let mut names = SubjectAlternativeName::new();
    names.dns("localhost");
    if case != "hostname" {
        names.ip("127.0.0.1");
    }
    leaf.append_extension(
        names
            .build(&leaf.x509v3_context(Some(issuer), None))
            .unwrap(),
    )
    .unwrap();
    let mut purpose = ExtendedKeyUsage::new();
    if case == "bad_purpose" {
        purpose.client_auth();
    } else {
        purpose.server_auth();
    }
    leaf.append_extension(purpose.build().unwrap()).unwrap();
    if case == "critical_extension" {
        let oid = Asn1Object::from_str("1.2.3.4.5").unwrap();
        let null = Asn1OctetString::new_from_bytes(&[5, 0]).unwrap();
        leaf.append_extension(X509Extension::new_from_der(&oid, true, &null).unwrap())
            .unwrap();
    }
    let signing_key = if case == "bad_signature" {
        &endpoint
    } else {
        signer
    };
    leaf.sign(signing_key, MessageDigest::sha256()).unwrap();
    let intermediates = if case == "chain" {
        vec![issuer.to_der().unwrap().into()]
    } else {
        vec![]
    };
    (leaf.build().to_der().unwrap().into(), intermediates, trust)
}
