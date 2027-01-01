//! Unit tests use the real device and storage implementation, with no
//! network-capable adapters for either messaging or HTTP.

use async_trait::async_trait;
use std::{io, sync::Arc, time::Duration};
use whatsapp_rust::{
    async_channel::Receiver,
    wacore::net::{
        HttpClient, HttpError, HttpRequest, HttpResponse, Transport, TransportError,
        TransportEvent, TransportFactory,
    },
};

pub(super) struct Offline;

#[async_trait]
impl HttpClient for Offline {
    async fn execute(&self, _: HttpRequest) -> Result<HttpResponse, HttpError> {
        Err(HttpError::adapter(io::Error::other("offline test")))
    }
}

#[async_trait]
impl TransportFactory for Offline {
    async fn create_transport(
        &self,
    ) -> Result<(Arc<dyn Transport>, Receiver<TransportEvent>), TransportError> {
        Err("offline test".into())
    }
}

#[tokio::test]
async fn linked_device_exports_the_account_and_releases_its_store() {
    use super::{Device, Update, linked, open, save_synthetic_device, session};
    use crate::whatsapp::tests::read;
    use serde_json::json;
    use tokio::time::timeout;

    let home = tempfile::tempdir().unwrap();
    let settings = read(home.path(), &json!({"extra":{"web_version":"2.3000.1"}}));
    session::prepare(&settings.session, true).unwrap();
    save_synthetic_device(&settings.session).await;
    let mut device = Device::start(&settings, false).await.unwrap();
    let Update::Version(selection) = timeout(Duration::from_secs(5), device.next())
        .await
        .unwrap()
        .unwrap()
    else {
        panic!("the build must be selected before the socket opens");
    };
    assert_eq!(selection.build.version, [2, 3000, 1]);
    assert_eq!(
        selection.build.source,
        "whatsapp.web_version in config.yaml"
    );
    let identity = device.account(&settings.session).await.unwrap();
    assert_eq!(
        identity,
        json!({"id":"15550000001:4@s.whatsapp.net","name":"Fixture"})
    );
    timeout(Duration::from_secs(10), device.shutdown())
        .await
        .unwrap();
    let store = open(&settings.session).await.unwrap();
    assert!(linked(&store).await.unwrap());
}

#[test]
fn only_a_stop_that_lost_something_gets_a_warning() {
    use super::ended_as_usual;
    use whatsapp_rust::{BotRunOutcome, DrainOutcome, RunCompletionReason};

    let stopped = BotRunOutcome::Completed(RunCompletionReason::ShutdownRequested);
    let removed_on_the_phone =
        BotRunOutcome::Completed(RunCompletionReason::AutoReconnectDisabled {
            connection: None,
            connect_error: None,
            protocol_error: None,
        });
    assert!(ended_as_usual(DrainOutcome::Completed, &stopped));
    assert!(ended_as_usual(DrainOutcome::Unobserved, &stopped));
    assert!(ended_as_usual(
        DrainOutcome::Completed,
        &removed_on_the_phone
    ));
    assert!(!ended_as_usual(DrainOutcome::Failed, &stopped));
    assert!(!ended_as_usual(DrainOutcome::TimedOut, &stopped));
    assert!(!ended_as_usual(
        DrainOutcome::Completed,
        &BotRunOutcome::AbortRequested
    ));
    assert!(!ended_as_usual(
        DrainOutcome::Completed,
        &BotRunOutcome::Unobserved
    ));
}

#[tokio::test]
async fn cancelled_publication_finishes_before_restart_and_preserves_the_new_pid() {
    use super::{Device, save_synthetic_device, session};
    use crate::{
        ConnectError,
        whatsapp::{reservation::Reservation, tests::read},
    };
    use serde_json::{Value, json};
    use std::{fs, io::Write};
    use tokio::{sync::oneshot, time::timeout};

    let home = tempfile::tempdir().unwrap();
    let settings = read(home.path(), &json!({"extra":{"web_version":"2.3000.1"}}));
    let lease = Reservation::acquire(&settings).await.unwrap();
    let files = session::Files::start(&settings, 3010).unwrap();
    let old_log = files.log.clone();
    let path = &settings.session;
    let pid = path.join("bridge.pid");
    save_synthetic_device(path).await;
    let mut device = Device::start(&settings, false).await.unwrap();

    let (writing, started) = oneshot::channel();
    let (release, blocked) = oneshot::channel();
    let dir = path.clone();
    let mut publication = Box::pin(device.publish(move || {
        writing.send(()).unwrap();
        blocked.blocking_recv().unwrap();
        session::record_account(&dir, "15550000001:4@s.whatsapp.net", "First", &json!({}))
    }));
    tokio::select! {
        result=&mut publication=>panic!("writer finished before release: {result:?}"),
        result=started=>result.unwrap(),
    }
    drop(publication);
    drop(files);
    assert!(!pid.exists());
    let stop = async move {
        device.shutdown().await;
        lease.release().await;
    };
    tokio::pin!(stop);
    tokio::select! {
        biased;
        ()=&mut stop=>panic!("a pending publication must retain the reservation"),
        ()=tokio::task::yield_now()=>(),
    }
    assert!(matches!(
        Reservation::acquire(&settings).await,
        Err(ConnectError::Fatal {
            code: "whatsapp-session_lock",
            ..
        })
    ));
    release.send(()).unwrap();
    timeout(Duration::from_secs(10), stop).await.unwrap();
    let account =
        || serde_json::from_slice::<Value>(&fs::read(path.join("creds.json")).unwrap()).unwrap();
    assert_eq!(account()["me"]["name"], "First");

    let lease = Reservation::acquire(&settings).await.unwrap();
    let next = session::Files::start(&settings, 3011).unwrap();
    session::record_account(path, "15550000002:2@s.whatsapp.net", "Second", &json!({})).unwrap();
    let owner = fs::read(&pid).unwrap();
    writeln!(&*old_log, "delayed first log").unwrap();
    drop(old_log);
    assert_eq!(fs::read(&pid).unwrap(), owner);
    assert_eq!(account()["me"]["name"], "Second");
    drop(next);
    assert!(!pid.exists());
    lease.release().await;
}

#[tokio::test]
async fn hermes_bridge_reports_one_restart_per_close() {
    use super::{Bridge, Device, Update, session};
    use crate::{Proxies, testing::Recorder, whatsapp::tests::read};
    use serde_json::json;
    let home = tempfile::tempdir().unwrap();
    let settings = Arc::new(read(
        home.path(),
        &json!({"extra":{"web_version":"2.3000.1"}}),
    ));
    let files = session::Files::start(&settings, 3011).unwrap();
    let mut device = Device::start(&settings, true).await.unwrap();
    let bridge = Bridge::new(settings.clone(), device.transport(), files);
    assert_eq!(bridge.health()["status"], "disconnected");
    let gateway = Recorder::new(&json!({}), Proxies::default());
    for reason in [515, 428] {
        device
            .update(
                &bridge,
                &gateway,
                &Update::Closed {
                    reason,
                    detail: String::new(),
                },
            )
            .await
            .unwrap();
    }
    let log = std::fs::read_to_string(settings.session.with_file_name("bridge.log")).unwrap();
    assert_eq!(log.matches("Reconnecting").count(), 1);
    assert!(log.contains("requested restart (code 515)"));
    drop(bridge);
    device.shutdown().await;
}
