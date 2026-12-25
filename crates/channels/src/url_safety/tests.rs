use super::*;
use crate::testing::{Log, Oracle, compare_generated, read_json};
use proptest::prelude::*;
use serde_json::json;

fn addresses(answers: &Value) -> io::Result<Vec<DnsAnswer>> {
    answers
        .as_array()
        .ok_or_else(|| io::Error::other("name not found"))?
        .iter()
        .map(|value| {
            let text = value.as_str().unwrap();
            text.parse::<IpAddr>()
                .map(|ip| DnsAnswer {
                    ip,
                    text: text.to_owned(),
                })
                .map_err(io::Error::other)
        })
        .collect()
}

async fn decision(case: &Value) -> Value {
    let policy = UrlPolicy::read(
        &case["profile"],
        &case["managed"],
        case["override"].as_str(),
    );
    let url = case["url"].as_str().unwrap();
    let proxy = case["proxy"] == true;
    Log::start();
    let allowed = policy
        .check(url, proxy, |_| {
            std::future::ready(addresses(&case["addresses"]))
        })
        .await;
    let mut result = json!({"allowed":allowed,"log":Log::lines(),"safe":safe_url_for_log(url)});
    if let Some(name) = case["connect"].as_str() {
        let addresses = addresses(case.get("next").unwrap_or(&case["addresses"]));
        let scheme = if url.starts_with("https:") {
            "https"
        } else {
            "http"
        };
        match policy.validated(name, 443, scheme, addresses) {
            Ok(ips) => {
                result["connect"] = json!(
                    ips.into_iter()
                        .map(|ip| ip.ip().to_string())
                        .collect::<Vec<_>>()
                );
            }
            Err(message) => result["connect_error"] = Value::String(message),
        }
    }
    result
}

#[tokio::test]
async fn all_addresses_are_checked_even_after_the_candidate_limit() {
    let input: Value = read_json("url_cases.json");
    let answers: Value = read_json("url_answers.json");
    let cases = input["addresses"].as_array().unwrap();
    let expected = answers["addresses"].as_array().unwrap();
    assert_eq!(cases.len(), expected.len());
    for (case, reference) in cases.iter().zip(expected) {
        pretty_assertions::assert_eq!(&decision(case).await, reference, "{case}");
    }
}

#[test]
#[ignore = "requires test-kit/venv and Hermes"]
fn generated_dns_answers_match_hermes() {
    let oracle = Oracle::start("url_oracle.py", &["hermes", "serve"]);
    let ip = prop_oneof![
        any::<std::net::Ipv4Addr>().prop_map(|addr| addr.to_string()),
        any::<std::net::Ipv6Addr>().prop_map(|addr| addr.to_string()),
        any::<std::net::Ipv4Addr>().prop_map(|addr| addr.to_ipv6_mapped().to_string()),
    ];
    let strategy=(prop::collection::vec(ip,0..12),any::<bool>()).prop_map(|(answers,allow)|{
        json!({"url":"https://one.test/media","addresses":answers,"connect":"one.test","profile":{"security":{"allow_private_urls":allow}}})
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    compare_generated(strategy, oracle, |case| runtime.block_on(decision(case)));
}
