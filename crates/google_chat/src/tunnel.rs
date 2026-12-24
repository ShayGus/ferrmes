//! The way to Pub/Sub through a web proxy, when the environment names one.
//!
//! The library of Google cannot use a proxy (`google-cloud-pubsub` 1.9.0). So it talks to a door on this computer, and
//! the door leads through the proxy to Google, with TLS.

use std::{io, net::Ipv4Addr};

use http::Uri;
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::{
    client::{
        legacy::connect::{HttpConnector, proxy::Tunnel},
        proxy::matcher::Matcher,
    },
    rt::TokioIo,
};
use tokio::{
    io::copy_bidirectional,
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};
use tower::ServiceExt as _;

const PUBSUB: &str = "https://pubsub.googleapis.com";

/// The door. It closes when nobody needs it any more.
pub struct Door {
    /// The address for the library of Google.
    pub address: String,
    work: JoinHandle<()>,
}

impl Drop for Door {
    fn drop(&mut self) {
        self.work.abort();
    }
}

impl Door {
    /// `None` when Pub/Sub needs no proxy.
    pub async fn open() -> io::Result<Option<Self>> {
        let Some(proxy) = Matcher::from_env().intercept(&Uri::from_static(PUBSUB)) else {
            return Ok(None);
        };
        let mut tunnel = Tunnel::new(proxy.uri().clone(), HttpConnector::new());
        if let Some(login) = proxy.basic_auth() {
            tunnel = tunnel.with_auth(login.clone());
        }
        let way = HttpsConnectorBuilder::new()
            .with_provider_and_platform_verifier(rustls::crypto::aws_lc_rs::default_provider())
            .map_err(io::Error::other)?
            .https_only()
            .enable_http2()
            .wrap_connector(tunnel);
        let door = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let address = format!("http://{}", door.local_addr()?);
        let work = tokio::spawn(async move {
            loop {
                match door.accept().await {
                    Ok((near, _)) => {
                        tokio::spawn(lead(near, way.clone()));
                    }
                    Err(error) => tracing::warn!("Pub/Sub has no connection: {error}"),
                }
            }
        });
        Ok(Some(Self { address, work }))
    }
}

async fn lead(mut near: TcpStream, way: HttpsConnector<Tunnel<HttpConnector>>) {
    match way.oneshot(Uri::from_static(PUBSUB)).await {
        // An end of one side is a normal end for the other one.
        Ok(far) => drop(copy_bidirectional(&mut near, &mut TokioIo::new(far)).await),
        Err(error) => tracing::warn!("The proxy does not lead to Pub/Sub: {error}"),
    }
}
