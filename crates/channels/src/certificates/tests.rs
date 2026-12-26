use std::collections::BTreeMap;

use rustls::{RootCertStore, client::WebPkiServerVerifier};

use super::*;
use crate::testing::{chain::chain, read_json};

fn verifiers() -> [Observed; 2] {
    let (_, _, trust) = chain("valid");
    let provider = Arc::new(aws_lc_rs::default_provider());
    let mut roots = RootCertStore::empty();
    roots.add(trust.clone()).unwrap();
    let platform = Verifier::new_with_extra_roots([trust], Arc::clone(&provider)).unwrap();
    let webpki = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider)
        .build()
        .unwrap();
    [
        Observed {
            platform: Arc::new(platform),
        },
        Observed { platform: webpki },
    ]
}

async fn check(observer: &Observed, case: &str, expected: &str) {
    let (leaf, chain, _) = chain(case);
    let host = if case == "dns_mismatch" {
        "other.invalid"
    } else {
        "127.0.0.1"
    };
    let name = ServerName::try_from(host).unwrap();
    let now = UnixTime::now();
    let verify = |client: &dyn ServerCertVerifier| {
        client
            .verify_server_cert(&leaf, &chain, &name, &[], now)
            .map(|_| ())
            .map_err(|error| error.to_string())
    };
    let original = verify(&*observer.platform);
    let report = Report::default();
    let result = report
        .scope(async {
            tokio::task::yield_now().await;
            verify(observer)
        })
        .await;
    assert_eq!(result, original, "changed validation for {case}");
    if expected == "ok" {
        result.unwrap();
        assert_eq!(report.diagnostic(), None);
    } else {
        let error = result.unwrap_err();
        assert_eq!(
            report.diagnostic().as_deref(),
            Some(expected),
            "{case}: {error}"
        );
    }
}

#[tokio::test]
async fn verification_results_and_recorded_python_diagnostics() {
    let answers: BTreeMap<String, String> = read_json("certificates.json");
    assert_eq!(answers.len(), 11);
    for verifier in verifiers() {
        for (case, expected) in &answers {
            check(&verifier, case, expected).await;
        }
    }
}

#[tokio::test]
async fn one_verifier_keeps_concurrent_diagnostics_separate() {
    let answers: BTreeMap<String, String> = read_json("certificates.json");
    let [verifier, _] = verifiers();
    tokio::join!(
        check(&verifier, "expired", &answers["expired"]),
        check(&verifier, "chain", &answers["chain"]),
        check(&verifier, "valid", &answers["valid"]),
    );
}
