//! `asyncio.open_connection`: a connection without HTTP, with TLS when the caller wants it. The IRC app talks over it.

use std::{io, net::SocketAddr};

use ferrmes_net::{
    connect::{connect_error, tls_error},
    error::Library,
};
use ferrmes_objects::{Args, Error, Names, Native, Result, Val};
use ferrmes_stdlib::streams::{Ends, limit_of};
use tokio::net::{TcpStream, lookup_host};
use tokio_rustls::{TlsConnector, rustls::pki_types::ServerName};

use crate::{errors::raised, ssl::trust_of};

pub(crate) const NAMES: Names = &[
    (
        "asyncio.streams:open_connection",
        Native::Function(|args, world| {
            Box::pin(async move { Ok(world.later(async move { open(&args).await })) })
        }),
    ),
    (
        "asyncio:open_connection",
        Native::Same("asyncio.streams:open_connection"),
    ),
];

async fn open(args: &Args) -> Result {
    let host = args.text(0, "host")?;
    let port = args.need(1, "port")?.int();
    let port = port.and_then(|port| u16::try_from(port).ok());
    let port = port
        .ok_or_else(|| Error::new("builtins:OverflowError", "connect(): port must be 0-65535."))?;
    let wire = connect(host, port).await?;
    let (ends, limit) = (Ends::of(&wire)?, limit_of(args)?);
    let secure = args.named("ssl").filter(|ssl| ssl.is_true());
    let Some(trust) = trust_of(secure) else {
        return Ok(Val::tuple(ends.streams(wire, limit)));
    };
    let name = args.named("server_hostname").and_then(Val::text);
    let name = name.unwrap_or(host);
    let wrong = |error| raised(&tls_error(error, name), Library::Websockets, "");
    let config = trust
        .config()
        .map_err(|error| wrong(io::Error::other(error)))?;
    let server = ServerName::try_from(name.to_owned())
        .map_err(|error| wrong(io::Error::new(io::ErrorKind::InvalidInput, error)))?;
    let wire = TlsConnector::from(config).connect(server, wire).await;
    Ok(Val::tuple(ends.streams(wire.map_err(wrong)?, limit)))
}

/// Tries each address of the host, as Python does. The error is the one of the first address.
async fn connect(host: &str, port: u16) -> Result<TcpStream> {
    let found = lookup_host((host, port))
        .await
        .map_err(|error| no_connection(error, None))?;
    let mut first = None;
    for address in found {
        match TcpStream::connect(address).await {
            Ok(wire) => return Ok(wire),
            Err(error) => {
                first.get_or_insert(no_connection(error, Some(&address)));
            }
        }
    }
    Err(first.unwrap_or_else(|| no_connection(io::ErrorKind::NotFound.into(), None)))
}

fn no_connection(error: io::Error, address: Option<&SocketAddr>) -> Error {
    raised(&connect_error(error, address), Library::Websockets, "")
}
