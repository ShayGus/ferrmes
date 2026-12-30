use super::{cases, recorder, server::Server, settings};
use crate::relay::{
    RelayIdentityProvider, RelayProvision, RelaySettings,
    http::{Api, Body, Request, Route},
    media::Media,
    settings::nonempty,
};
use crate::{
    Channel, ConnectError, RelayChannel,
    testing::{Log, tls::SELF_SIGNED},
};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader},
    net::{TcpListener, TcpStream},
    time::timeout,
};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct Account {
    visits: Mutex<Vec<PathBuf>>,
    failure: Option<String>,
    portal: Option<String>,
}

#[async_trait]
impl RelayIdentityProvider for Account {
    async fn resolve_nous_access_token(&self, home: &Path) -> Result<String, String> {
        self.visits.lock().unwrap().push(home.to_owned());
        if let Some(error) = &self.failure {
            return Err(error.clone());
        }
        Ok("mock.account.token".into())
    }
    async fn portal_base_url(&self, _home: &Path) -> Option<String> {
        self.portal.clone()
    }
}

async fn outcomes(settings: &RelaySettings, account: &Account) -> Value {
    let outcome = match settings.self_provision().await {
        RelayProvision::Failed => "failed",
        RelayProvision::Refused => "refused",
        RelayProvision::Provisioned => "provisioned",
        RelayProvision::Skipped => "skipped",
    };
    let id = settings
        .credentials()
        .map(|auth| auth.gateway_id)
        .or_else(|| nonempty(&settings.setting("relay_id")));
    let calls = account.visits.lock().unwrap().clone();
    assert!(calls.iter().all(|home| home == &settings.home));
    json!({
        "outcome":outcome,"problem":settings.provision_problem(),"policy":settings.send_policy().await,
        "pending":settings.provision_pending().await,"id":id,"has_delivery_key":settings.delivery_key().is_some(),
        "providers":vec!["profile";calls.len()]
    })
}

#[tokio::test]
async fn account_identity_provision_policy_and_link_requests_match_hermes() {
    let home = tempfile::tempdir().unwrap();
    let server = Server::start(None).await;
    for (index, (case, answer)) in cases("http").into_iter().enumerate() {
        let mut case: Value =
            serde_json::from_str(&case.to_string().replace("{base}", &server.base)).unwrap();
        if case["env"].get("GATEWAY_RELAY_URL").is_none() {
            case["env"]["GATEWAY_RELAY_URL"] = json!(server.base);
        }
        server.queue(&case["replies"]);
        let account = Arc::new(Account {
            failure: case["profile_error"].as_str().map(str::to_owned),
            ..Account::default()
        });
        let profile = settings(home.path(), &case["config"], &case["env"])
            .with_identity_provider(account.clone());
        let mut result = if let Some(actions) = case["actions"].as_array() {
            let mut links = Vec::new();
            for action in actions {
                links.push(profile.link_verb(action).await);
            }
            json!({"links":links})
        } else {
            outcomes(&profile, &account).await
        };
        let token = case["token"].as_str().unwrap_or("mock.account.token");
        result["calls"] = json!(
            server
                .calls()
                .iter()
                .map(|call| call.project(token))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            result,
            crate::testing::apply_brand_json(answer),
            "HTTP fixture {index}"
        );
    }
    server.finish().await;
}

async fn rejected_connection(case: &str, base: &str, home: &Path, proxy: Option<&str>) -> Value {
    let mut env = json!({"GATEWAY_RELAY_URL":base,"GATEWAY_RELAY_PLATFORMS":"telegram"});
    if let Some(proxy) = proxy {
        env["https_proxy"] = json!(proxy);
    }
    match case {
        "ambient" | "oauth" => {
            env["GATEWAY_RELAY_IDP_TOKEN_URL"] = json!(format!("{base}/idp"));
            if case == "oauth" {
                env["GATEWAY_RELAY_IDP_CLIENT_ID"] = json!("fixture");
                env["GATEWAY_RELAY_IDP_CLIENT_SECRET"] = json!("test-only");
            }
        }
        "websocket" | "provision" => (),
        _ => {
            env["GATEWAY_RELAY_ID"] = json!("fixture");
            env["GATEWAY_RELAY_SECRET"] = json!("test-only");
        }
    }
    let account = Arc::new(Account::default());
    let profile = settings(home, &json!({"telegram":{"require_mention":true}}), &env)
        .with_identity_provider(account.clone());
    match case {
        "websocket" | "signed_websocket" => {
            let channel = RelayChannel::new(profile, recorder());
            let ConnectError::Connection(error) = channel.connect(false).await.unwrap_err() else {
                panic!("a connection failure is not a permanent credential refusal");
            };
            json!(error)
        }
        "ambient" | "oauth" | "provision" => {
            let result = outcomes(&profile, &account).await;
            json!([result["outcome"], result["problem"], result["pending"]])
        }
        "policy" => json!(profile.send_policy().await),
        "link_get" | "link_post" => {
            let action = if case == "link_get" {
                "request"
            } else {
                "status"
            };
            profile
                .link_verb(&json!({"action":action,"platform":"telegram"}))
                .await
        }
        "download" => {
            let media = Media::new(&profile).unwrap();
            assert!(media.download(&profile, base, None).await.is_none());
            Value::Null
        }
        "upload" => {
            let media = Media::new(&profile).unwrap();
            let file = home.join("attachment.txt");
            tokio::fs::write(&file, b"fixture").await.unwrap();
            let error = media
                .upload(&profile, file.to_str().unwrap(), None)
                .await
                .unwrap_err();
            json!([null, error])
        }
        _ => panic!("unknown connection test {case}"),
    }
}

#[tokio::test]
async fn certificate_diagnostics_and_retry_counts_match_hermes() {
    let home = tempfile::tempdir().unwrap();
    for (case, expected) in cases("certificates") {
        Log::start();
        let address = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("https://{}", address.local_addr().unwrap());
        let done = CancellationToken::new();
        let server = async {
            let mut attempts = 0;
            loop {
                let incoming = tokio::select! {
                    ()=done.cancelled()=>break,
                    request=address.accept()=>request,
                };
                let (stream, _) = incoming.unwrap();
                attempts += 1;
                assert!(SELF_SIGNED.accept(stream).await.is_err());
            }
            attempts
        };
        let client = async {
            let result =
                rejected_connection(case.as_str().unwrap(), &base, home.path(), None).await;
            done.cancel();
            result
        };
        let (result, attempts) = timeout(Duration::from_secs(20), async {
            tokio::join!(client, server)
        })
        .await
        .unwrap();
        let warnings: Vec<_> = Log::lines()
            .into_iter()
            .filter(|line| line.contains("CERTIFICATE_VERIFY_FAILED"))
            .map(|line| line.replace(&base, "{base}"))
            .collect();
        let actual = json!({"result":result,"warnings":warnings,"attempts":attempts});
        assert_eq!(actual, expected, "{case}");
    }
}

async fn refuse_tunnel(stream: TcpStream, version: &str, status: reqwest::StatusCode) -> Value {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    stream.read_line(&mut line).await.unwrap();
    let target = line
        .strip_prefix("CONNECT ")
        .unwrap()
        .strip_suffix(" HTTP/1.1\r\n")
        .unwrap()
        .to_owned();
    let mut headers = serde_json::Map::new();
    loop {
        line.clear();
        assert_ne!(stream.read_line(&mut line).await.unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        let (key, value) = line.split_once(':').unwrap();
        assert!(
            headers
                .insert(key.to_ascii_lowercase(), json!(value.trim()))
                .is_none()
        );
    }
    assert!(!headers.contains_key("authorization"));
    let response = format!("{version} {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    stream.write_all(response.as_bytes()).await.unwrap();
    json!({"target":target,"headers":headers})
}

#[tokio::test]
async fn rejected_proxy_tunnels_match_urllib_and_websockets() {
    const BASE: &str = "https://relay.invalid";
    let home = tempfile::tempdir().unwrap();
    for (case, expected) in cases("proxies") {
        Log::start();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let status =
            reqwest::StatusCode::from_u16(serde_json::from_value(case[1].clone()).unwrap())
                .unwrap();
        let version = case[2].as_str().unwrap_or("HTTP/1.1");
        let auth = if status == 407 {
            "fixture:example@"
        } else {
            ""
        };
        let proxy = format!("http://{auth}{}", listener.local_addr().unwrap());
        let mut tunnels = Vec::new();
        let client =
            rejected_connection(case[0].as_str().unwrap(), BASE, home.path(), Some(&proxy));
        let server = async {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                tunnels.push(refuse_tunnel(stream, version, status).await);
            }
        };
        let result = timeout(Duration::from_secs(20), async {
            tokio::select! {
                result = client => result,
                () = server => unreachable!(),
            }
        })
        .await
        .unwrap_or_else(|_| panic!("proxy timeout for {case}"));
        let warnings: Vec<_> = Log::lines()
            .into_iter()
            .filter(|line| line.contains("Tunnel connection failed"))
            .map(|line| line.replace(BASE, "{base}"))
            .collect();
        let actual =
            json!({"result":result,"warnings":warnings,"attempts":tunnels.len(),"tunnels":tunnels});
        assert_eq!(actual, expected, "{case}");
    }
}

#[tokio::test]
async fn stored_portal_is_limited_to_known_hosts_and_scoped_operator_override_wins() {
    let home = tempfile::tempdir().unwrap();
    for (stored, override_url, expected) in [
        (
            "https://foreign.test",
            None,
            "https://portal.nousresearch.com/agents",
        ),
        (
            "http://localhost:9876",
            None,
            "http://localhost:9876/agents",
        ),
        (
            "http://localhost:9876",
            Some("https://portal.test/"),
            "https://portal.test/agents",
        ),
    ] {
        let provider = Account {
            portal: Some(stored.into()),
            ..Account::default()
        };
        let profile = settings(
            home.path(),
            &Value::Null,
            &json!({"HERMES_PORTAL_BASE_URL":override_url}),
        )
        .with_identity_provider(Arc::new(provider));
        assert_eq!(profile.link_status().await.unwrap()["portal_url"], expected);
    }
}

#[tokio::test(start_paused = true)]
async fn retry_schedule_and_cancellation_follow_the_boot_policy() {
    let home = tempfile::tempdir().unwrap();
    let account = Arc::new(Account {
        failure: Some("unavailable".into()),
        ..Account::default()
    });
    let profile = settings(
        home.path(),
        &Value::Null,
        &json!({"GATEWAY_RELAY_URL":"https://connector.test"}),
    )
    .with_identity_provider(account.clone());
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    let retry = tokio::spawn(async move { profile.retry_self_provision(&stop).await });
    tokio::task::yield_now().await;
    for (index, delay) in [5, 30, 120, 300, 300].into_iter().enumerate() {
        tokio::time::advance(Duration::from_secs(delay - 1)).await;
        tokio::task::yield_now().await;
        assert_eq!(account.visits.lock().unwrap().len(), index);
        tokio::time::advance(Duration::from_secs(1)).await;
        tokio::task::yield_now().await;
        assert_eq!(account.visits.lock().unwrap().len(), index + 1);
    }
    assert_eq!(
        RelayProvision::Refused.retry(2),
        Some(Duration::from_secs(600))
    );
    cancel.cancel();
    assert!(!retry.await.unwrap());
}

#[tokio::test]
async fn a_successful_boot_retry_posts_policy_and_keeps_other_profiles_unchanged() {
    let home = tempfile::tempdir().unwrap();
    let server = Server::start(None).await;
    server.queue(&json!([[403,{"error":"temporary"},{"Proxy-Status":"egress"}],[200,{"secret":"synthetic","gatewayId":"issued"}],[200,{}]]));
    let env = json!({"GATEWAY_RELAY_URL":server.base,"GATEWAY_RELAY_PLATFORMS":"slack","SLACK_ALLOW_BOTS":"all"});
    let profile = settings(home.path(), &Value::Null, &env)
        .with_identity_provider(Arc::new(Account::default()));
    let sibling = settings(home.path(), &Value::Null, &env);
    assert_eq!(profile.self_provision().await, RelayProvision::Failed);
    assert!(
        profile
            .provision_problem()
            .unwrap()
            .contains("proxy-status=egress")
    );
    let retry = profile.clone();
    tokio::time::pause();
    let task =
        tokio::spawn(async move { retry.retry_self_provision(&CancellationToken::new()).await });
    tokio::task::yield_now().await;
    tokio::time::advance(Duration::from_secs(5)).await;
    tokio::time::resume();
    assert!(task.await.unwrap());
    assert!(profile.provision_problem().is_none());
    assert_eq!(profile.credentials().unwrap().gateway_id, "issued");
    assert!(sibling.credentials().is_none());
    assert_eq!(server.calls().len(), 3);
    server.finish().await;
}

#[tokio::test]
async fn redirects_never_forward_bearers_across_origins_or_store_plaintext_credentials() {
    let home = tempfile::tempdir().unwrap();
    let origin = Server::start(None).await;
    let other = Server::start(None).await;
    origin.queue(&json!([[302,"",{"Location":format!("{}/other",other.base)}],[302,"",{"Location":"http://outside.test/token"}]]));
    other.queue(&json!([[200, {}]]));
    let profile = settings(home.path(), &Value::Null, &Value::Null);
    let post = || Request {
        url: &origin.base,
        bearer: Some("fixture"),
        body: Body::Json(&Value::Null),
        api: Api::Provision,
    };
    assert!(post().send(&profile).await.unwrap().success());
    let foreign = other.calls();
    assert_eq!(foreign[0].method, "GET");
    assert!(foreign[0].header("authorization").is_none());
    assert!(
        post()
            .send(&profile)
            .await
            .err()
            .unwrap()
            .contains("redirect refused")
    );
    assert_eq!(origin.calls().len(), 2);
    origin.finish().await;
    other.finish().await;
}

#[test]
fn proxy_priority_depends_on_protocol_and_credentials() {
    let home = tempfile::tempdir().unwrap();
    let env = json!({"wss_proxy":"http://one.test","ws_proxy":"http://two.test","socks_proxy":"http://socks.test","https_proxy":"http://three.test","http_proxy":"http://four.test","no_proxy":"skip.test"});
    let profile = settings(home.path(), &Value::Null, &env);
    let proxy = |url: &str, route| profile.proxy(&url.parse().unwrap(), route);
    assert_eq!(
        proxy("https://dest.test", Route::AuthenticatedWebSocket).as_deref(),
        Some("http://one.test")
    );
    assert_eq!(
        proxy("http://localhost", Route::AuthenticatedWebSocket),
        None
    );
    assert_eq!(
        proxy("http://localhost", Route::WebSocket).as_deref(),
        Some("http://two.test")
    );
    assert_eq!(proxy("https://sub.skip.test", Route::WebSocket), None);
    assert_eq!(
        proxy("https://dest.test", Route::Connector).as_deref(),
        Some("http://three.test")
    );
    let profile = settings(
        home.path(),
        &Value::Null,
        &json!({"SOCKS_PROXY":"http://socks.test","https_proxy":"http://fallback.test"}),
    );
    assert_eq!(
        profile
            .proxy(&"https://dest.test".parse().unwrap(), Route::WebSocket)
            .as_deref(),
        Some("socks5h://socks.test")
    );
}
