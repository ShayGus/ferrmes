//! The connections between Rust and the Python program.
//!
//! One answer of the agent makes hundreds of calls to Rust, and the original function often needs less time than a
//! change from one thread to the next. So there is more than one connection. The first one is for all functions that
//! wait together with other ones. Each of the others belongs to one call at a time: the thread of Python that calls
//! reads the answer itself, and here one thread reads the call and does the work.

use std::{io, os::unix::net::UnixStream as Socket, sync::Arc, thread};

use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{
        UnixStream,
        unix::{OwnedReadHalf, OwnedWriteHalf},
    },
    runtime,
    sync::mpsc,
};

use super::Rules;

/// Answers the calls that come through this connection until Python closes it. `first` is the first line for Python.
pub(in crate::gateway) async fn serve(
    connection: Socket,
    rules: Arc<Rules>,
    first: Option<String>,
    lines: mpsc::UnboundedReceiver<String>,
) -> io::Result<()> {
    connection.set_nonblocking(true)?;
    let (input, output) = UnixStream::from_std(connection)?.into_split();
    tokio::select! {
        end = write(output, first, lines) => end,
        end = read(input, &rules) => end,
    }
}

async fn write(
    mut output: OwnedWriteHalf,
    first: Option<String>,
    mut lines: mpsc::UnboundedReceiver<String>,
) -> io::Result<()> {
    if let Some(mut line) = first {
        line.push('\n');
        output.write_all(line.as_bytes()).await?;
    }
    while let Some(mut line) = lines.recv().await {
        line.push('\n');
        output.write_all(line.as_bytes()).await?;
    }
    Ok(())
}

/// Takes the lines of the program in their order.
async fn read(input: OwnedReadHalf, rules: &Arc<Rules>) -> io::Result<()> {
    let mut lines = BufReader::new(input).lines();
    while let Some(line) = lines.next_line().await? {
        rules.receive(&line);
    }
    Ok(())
}

/// Starts a thread that answers the calls of this connection, one after the other.
pub(in crate::gateway) fn open(rules: &Rules, connection: Socket) -> io::Result<()> {
    let (to_python, lines) = mpsc::unbounded_channel();
    let send = move |message: &Value| {
        // Nobody waits for the answer when the program has ended.
        to_python.send(message.to_string()).ok();
    };
    let rules = Arc::new(rules.with_a_thread(send));
    let runtime = runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let serve = async {
        if let Err(error) = serve(connection, rules, None, lines).await {
            tracing::error!(%error, "a connection to the Python program of Hermes broke");
        }
    };
    thread::Builder::new()
        .name("channel".to_owned())
        .spawn(move || runtime.block_on(serve))?;
    Ok(())
}
