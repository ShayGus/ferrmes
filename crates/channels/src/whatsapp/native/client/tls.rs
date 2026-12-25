//! Observe certificate rejections from the native transport. Baileys reports
//! them as WebSocket closures to the gateway and the pairing UI.

use std::sync::Arc;

use async_trait::async_trait;
use rustls::{RootCertStore, client::WebPkiServerVerifier};
use tokio::sync::mpsc;
use tokio_rustls::TlsConnector;
use whatsapp_rust::{
    async_channel::Receiver,
    transport::{
        Connector, TokioWebSocketTransportFactory, Transport, TransportError, TransportEvent,
        TransportFactory, default_tls_connector,
    },
};

use super::super::Update;
use crate::{
    ConnectError,
    certificates::{self, Problem, Report},
    whatsapp::session::storage_error,
};

struct Observed {
    socket: TokioWebSocketTransportFactory,
    inbox: mpsc::Sender<Update>,
}

pub(in crate::whatsapp::native) fn factory(
    socket: TokioWebSocketTransportFactory,
    inbox: mpsc::Sender<Update>,
) -> Result<impl TransportFactory, ConnectError> {
    let Connector::Rustls(tls) = default_tls_connector().map_err(storage_error)? else {
        return Err(storage_error("Expected the WhatsApp rustls connector"));
    };
    // Preserve the provider and session settings of whatsapp-rust 0.9.0.
    // Its default uses WebPkiServerVerifier with this same Mozilla root set.
    let mut config = tls.config().as_ref().clone();
    let roots: RootCertStore = webpki_roots::TLS_SERVER_ROOTS.iter().cloned().collect();
    let verifier = WebPkiServerVerifier::builder_with_provider(
        Arc::new(roots),
        config.crypto_provider().clone(),
    )
    .build()
    .map_err(storage_error)?;
    certificates::observe(&mut config, verifier);
    let connector = Connector::Rustls(TlsConnector::from(Arc::new(config)));
    Ok(Observed {
        socket: socket.with_connector(connector),
        inbox,
    })
}

#[async_trait]
impl TransportFactory for Observed {
    async fn create_transport(
        &self,
    ) -> Result<(Arc<dyn Transport>, Receiver<TransportEvent>), TransportError> {
        // The native factory polls the TLS handshake in this same future.
        // A fresh report keeps later socket failures independent of this dial.
        let report = Report::default();
        let result = report.scope(self.socket.create_transport()).await;
        if result.is_err()
            && let Some(problem) = report.problem()
        {
            drop(self.inbox.send(rejected(problem)).await);
        }
        result
    }
}

fn rejected(problem: &Problem) -> Update {
    let message = match problem {
        // Node's ERR_TLS_CERT_ALTNAME_INVALID follows Baileys' retryable
        // error-code branch. Hermes displays only its status.
        Problem::NameMismatch(_) => {
            return Update::Certificate {
                reason: 408,
                detail: String::new(),
            };
        }
        Problem::SelfSigned => {
            "self-signed certificate; if the root CA is installed locally, try running Node.js with --use-system-ca"
        }
        Problem::SelfSignedChain => "self-signed certificate in certificate chain",
        Problem::MissingIssuer => {
            "unable to verify the first certificate; if the root CA is installed locally, try running Node.js with --use-system-ca"
        }
        Problem::Expired => "certificate has expired",
        Problem::NotYetValid => "certificate is not yet valid",
        Problem::Revoked => "certificate revoked",
        Problem::BadSignature => "certificate signature failure",
        Problem::UnhandledCriticalExtension => "unhandled critical extension",
        Problem::InvalidPurpose => "unsuitable certificate purpose",
        Problem::Other => "certificate verify failed",
    };
    Update::Certificate {
        reason: 500,
        detail: format!("WebSocket Error ({message})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        testing::{read_json, tls::SELF_SIGNED},
        whatsapp::{bridge, native::pair, version},
    };
    use serde_json::{Value, json};
    use std::time::Duration;
    use tokio::{net::TcpListener, time::timeout};
    use whatsapp_rust::{ClientUploadError, http::HttpError};

    fn check_close(event: Update, expected: &Value) {
        let Update::Certificate { reason, detail } = event else {
            panic!("expected certificate rejection");
        };
        assert_eq!(reason, expected["reason"]);
        assert_eq!(
            json!(pair::close_failure(reason, &detail)),
            expected["pair"]
        );
        let mut refused = 0;
        let (delay, hint) = version::closed(&mut refused, reason);
        assert_eq!(
            json!({
                "delayMs":delay.as_millis(), "refused":refused, "hint":hint
            }),
            expected["close"]
        );
    }

    #[test]
    fn certificate_closures_and_media_errors_match_baileys() {
        let cases: Value = read_json("whatsapp_build_cases.json");
        let answers: Value = read_json("whatsapp_build_answers.json");
        for case in cases["certificates"].as_array().unwrap() {
            let name = case.as_str().unwrap();
            let expected = &answers["certificates"][name];
            let problem = match name {
                "self_signed" => Problem::SelfSigned,
                "chain" => Problem::SelfSignedChain,
                "missing_issuer" => Problem::MissingIssuer,
                "expired" => Problem::Expired,
                "future" => Problem::NotYetValid,
                "hostname" => Problem::NameMismatch("127.0.0.1".into()),
                "bad_purpose" => Problem::InvalidPurpose,
                "critical_extension" => Problem::UnhandledCriticalExtension,
                other => panic!("unknown certificate fixture {other}"),
            };
            check_close(rejected(&problem), expected);
            let error = ClientUploadError::Http(HttpError::adapter(std::io::Error::other(
                format!("synthetic rejected peer: {problem:?}"),
            )));
            let response = bridge::Error::failed(super::super::upload_error(&error));
            assert_eq!(
                json!({"status":response.0.as_u16(),"error":response.1}),
                expected["upload"]
            );
        }
    }

    #[tokio::test]
    async fn native_socket_reports_only_the_failed_certificate_attempt() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("wss://{}", listener.local_addr().unwrap());
        let (tx, mut rx) = mpsc::channel(1);
        let socket = factory(TokioWebSocketTransportFactory::new().with_url(url), tx).unwrap();
        let answers: Value = read_json("whatsapp_build_answers.json");
        timeout(Duration::from_secs(10), async {
            for tls in [true, false] {
                let peer = async {
                    let (stream, _) = listener.accept().await.unwrap();
                    if tls {
                        assert!(SELF_SIGNED.accept(stream).await.is_err());
                    }
                };
                let (result, ()) = tokio::join!(socket.create_transport(), peer);
                assert!(result.is_err());
                if tls {
                    check_close(
                        rx.try_recv().unwrap(),
                        &answers["certificates"]["self_signed"],
                    );
                } else {
                    assert!(matches!(
                        rx.try_recv(),
                        Err(mpsc::error::TryRecvError::Empty)
                    ));
                }
            }
        })
        .await
        .unwrap();
    }
}
