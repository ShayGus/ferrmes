//! Interactive and dashboard pairing use the same client and private store.
//! Only the interactive command may ask for a passkey.
use std::{
    io::{self, Write},
    os::fd::AsFd,
    path::{Path, PathBuf},
    time::Duration,
};

use rustix::{
    event::{PollFd, PollFlags, poll},
    io::{read, retry_on_intr},
};
use serde_json::{Value, json};
use tokio::{
    task::{JoinSet, spawn_blocking},
    time::sleep,
};
use whatsapp_rust::{passkey::Assertion, prelude::Event};

use super::{Device, Update, verification};
use crate::ConnectError;
use crate::whatsapp::{WhatsAppSettings, session::fatal};

enum Failure {
    Passkey(String),
    Closed(i32, String),
    Other(String),
    Interrupted,
}

impl From<String> for Failure {
    fn from(reason: String) -> Self {
        Self::Other(reason)
    }
}

enum Reply {
    Verified(Assertion),
    Confirm,
}

fn read_confirmation(input: &impl AsFd, cancelled: &io::PipeReader) -> io::Result<bool> {
    let mut fds = [
        PollFd::new(cancelled, PollFlags::IN),
        PollFd::new(input, PollFlags::IN),
    ];
    let mut answer = Vec::new();
    loop {
        retry_on_intr(|| poll(&mut fds, None))?;
        if !fds[0].revents().is_empty() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let mut byte = [0];
        if retry_on_intr(|| read(input, &mut byte[..]))? == 0 || byte[0] == b'\n' {
            break;
        }
        answer.push(byte[0]);
    }
    let line =
        std::str::from_utf8(&answer).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(line.trim().eq_ignore_ascii_case("y"))
}

async fn confirmation(code: String) -> Result<(), String> {
    // Dropping a task cannot interrupt a blocking stdin read. Keep the writer
    // on the async side so superseding this prompt wakes the reader as well.
    let (cancelled, _cancel_on_drop) = io::pipe().map_err(|e| e.to_string())?;
    let approved = spawn_blocking(move || {
        let input = io::stdin().lock();
        print!("Does the code {code} match your phone? [y/N] ");
        io::stdout().flush()?;
        read_confirmation(&input, &cancelled)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    if approved {
        Ok(())
    } else {
        Err("Owner declined passkey confirmation".into())
    }
}

pub(super) fn close_failure(code: i32, detail: &str) -> Option<String> {
    if matches!(code, 408 | 428 | 502..=504 | 515) {
        return None;
    }
    let reason = format!("{code} {detail}")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    Some(format!(
        "WhatsApp closed the connection before linking ({reason}). Run pairing again; if it repeats, run `hermes update` (WhatsApp may have refused this WhatsApp Web version)."
    ))
}

impl Device {
    fn pairing_closed(
        &mut self,
        interactive: bool,
        code: i32,
        detail: &str,
        emit: &mut (dyn FnMut(Value) + Send),
    ) -> Result<(), Failure> {
        if let Some(error) = close_failure(code, detail) {
            let message = format!("{error} Tried {}.", self.describe_version());
            return Err(Failure::Closed(code, message));
        }
        if let Some((delay, _)) = self.selector.schedule(&mut 0, code) {
            emit(json!({"event":"disconnected","reason":code}));
            if interactive {
                println!("{}", super::reconnect_message(code, delay));
            }
        }
        Ok(())
    }

    async fn reply(&self, answer: Reply) -> Result<(), String> {
        match answer {
            Reply::Verified(assertion) => self.client.send_passkey_response(assertion).await,
            Reply::Confirm => self.client.send_passkey_confirmation().await,
        }
        .map_err(|e| e.to_string())
    }

    async fn pair_loop(
        &mut self,
        settings: &WhatsAppSettings,
        browser: Option<&Path>,
        interactive: bool,
        emit: &mut (dyn FnMut(Value) + Send),
    ) -> Result<(), Failure> {
        let mut verification = JoinSet::<Result<Reply, String>>::new();
        loop {
            let event = tokio::select! {
                biased;
                event=self.next()=>event.map_err(|e|e.to_string())?,
                Some(answer)=verification.join_next(),if !verification.is_empty()=>{
                    let answer=answer.map_err(|e|Failure::Passkey(e.to_string()))?.map_err(Failure::Passkey)?;
                    self.reply(answer).await.map_err(Failure::Passkey)?;
                    continue;
                }
            };
            let event = match event {
                Update::PairingQr(Some(code)) => {
                    emit(json!({"event":"qr","qr":code}));
                    continue;
                }
                Update::PairingQr(None) => {
                    verification = JoinSet::new();
                    self.pairing_closed(interactive, 408, "", emit)?;
                    continue;
                }
                Update::Native(event) => event,
                Update::Closed { reason, detail } => {
                    verification = JoinSet::new();
                    self.pairing_closed(interactive, reason, &detail, emit)?;
                    continue;
                }
                Update::Version(selection) => {
                    if interactive {
                        if let Some(message) = selection.message {
                            println!("{message}");
                        }
                        println!("Connecting with {}.", selection.build);
                    }
                    continue;
                }
            };
            match event.as_ref() {
                Event::Connected(_) => {
                    let user = self
                        .account(&settings.session)
                        .await
                        .map_err(|e| e.to_string())?;
                    emit(json!({"event":"connected","user":user}));
                    sleep(Duration::from_secs(2)).await;
                    return Ok(());
                }
                Event::PairError(error) => return Err(error.error.clone().into()),
                Event::PairPasskeyRequest(request) => {
                    let Some(browser) = browser.map(Path::to_owned) else {
                        return Err(Failure::Other("passkey_required".into()));
                    };
                    // Superseding or disconnecting must invalidate the entire prompt,
                    // including a late response to an earlier confirmation code.
                    verification = JoinSet::new();
                    let raw = request.request_options_json.clone();
                    println!("Complete passkey verification in the browser window.");
                    verification.spawn(async move {
                        verification::verify(&browser, &raw)
                            .await
                            .map(Reply::Verified)
                    });
                }
                Event::PairPasskeyConfirmation(prompt) => {
                    if browser.is_none() {
                        return Err(Failure::Other("passkey_required".into()));
                    }
                    verification = JoinSet::new();
                    let code = prompt.code.clone();
                    let skip = prompt.skip_handoff_ux;
                    verification.spawn(async move {
                        if !skip {
                            confirmation(code).await?;
                        }
                        Ok(Reply::Confirm)
                    });
                }
                Event::PairPasskeyError(error) => {
                    return Err(Failure::Passkey(error.error.clone()));
                }
                Event::LoggedOut(_) => return Err(Failure::Closed(401, "logged_out".into())),
                _ => (),
            }
        }
    }
}

pub(in crate::whatsapp) async fn pair(
    settings: &WhatsAppSettings,
    browser: Option<PathBuf>,
    dashboard: Option<tokio_util::sync::CancellationToken>,
    emit: &mut (dyn FnMut(Value) + Send),
) -> Result<(), ConnectError> {
    emit(json!({"event":"started","session":settings.session}));
    let mut device = match Device::start(settings, true).await {
        Ok(device) => device,
        Err(error) => {
            emit(json!({"event":"error","error":error.to_string()}));
            return Err(error);
        }
    };
    let interactive = dashboard.is_none();
    let outcome = device.pair_loop(settings, browser.as_deref(), interactive, emit);
    let result = tokio::select! {
        result=outcome=>result,
        ()=async {
            if let Some(stop)=dashboard { stop.cancelled().await; }
            else {drop(tokio::signal::ctrl_c().await);}
        }=>Err(Failure::Interrupted),
    };
    device.shutdown().await;
    if let Err(failure) = result {
        let message = match failure {
            Failure::Closed(reason, error) => {
                emit(json!({"event":"error","error":error,"reason":reason}));
                error
            }
            Failure::Passkey(error) => {
                if interactive {
                    emit(json!({"event":"error","error":error,"passkey":true}));
                } else {
                    emit(json!({"event":"error","error":error}));
                }
                error
            }
            Failure::Other(error) => {
                emit(json!({"event":"error","error":error}));
                error
            }
            Failure::Interrupted => "WhatsApp pairing interrupted".into(),
        };
        return Err(fatal("whatsapp_not_paired", message, false));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{close_failure, read_confirmation};
    use std::{
        io::{self, Write},
        time::Duration,
    };

    #[tokio::test]
    async fn cancelled_confirmation_releases_input_for_the_next_prompt() {
        let (input, mut keyboard) = io::pipe().unwrap();
        let (cancelled, writer) = io::pipe().unwrap();
        let (started, ready) = tokio::sync::oneshot::channel();
        let task = tokio::task::spawn_blocking(move || {
            started.send(()).unwrap();
            let outcome = read_confirmation(&input, &cancelled);
            (input, outcome)
        });
        ready.await.unwrap();
        drop(writer);
        let (input, result) = tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
        let (cancelled, _writer) = io::pipe().unwrap();
        keyboard.write_all(b" Y \nno\n").unwrap();
        drop(keyboard);
        assert!(read_confirmation(&input, &cancelled).unwrap());
        assert!(!read_confirmation(&input, &cancelled).unwrap());
    }

    #[test]
    fn pairing_retries_only_recoverable_closures() {
        for code in [408, 428, 502, 503, 504, 515] {
            assert_eq!(close_failure(code, ""), None);
        }
        for code in [403, 405, 411, 500] {
            assert!(
                close_failure(code, " refu\n sed ")
                    .unwrap()
                    .contains(&format!("({code} refu sed)"))
            );
        }
    }

    #[tokio::test]
    async fn hermes_pairing_waits_once_per_recoverable_close() {
        use super::{Device, Failure, Update, json};
        use crate::whatsapp::{session, tests::read};
        let home = tempfile::tempdir().unwrap();
        let settings = read(home.path(), &json!({"extra":{"web_version":"2.3000.1"}}));
        session::prepare(&settings.session, true).unwrap();
        let mut device = Device::start(&settings, true).await.unwrap();
        tokio::time::pause();
        for (reason, seconds) in [(428, 3), (515, 1)] {
            let (tx, rx) = tokio::sync::mpsc::channel(4);
            device.inbox = rx;
            for code in [reason, 428, 403] {
                assert!(
                    tx.try_send(Update::Closed {
                        reason: code,
                        detail: String::new()
                    })
                    .is_ok()
                );
            }
            let mut events = vec![];
            let start = tokio::time::Instant::now();
            let result = device
                .pair_loop(&settings, None, false, &mut |v| events.push(v))
                .await;
            assert!(matches!(result, Err(Failure::Closed(403, _))));
            assert_eq!(events, [json!({"event":"disconnected","reason":reason})]);
            device.selector.next().await;
            assert!(
                (Duration::from_secs(seconds)
                    ..=Duration::from_secs(seconds) + Duration::from_millis(1))
                    .contains(&start.elapsed())
            );
        }
        let (tx, rx) = tokio::sync::mpsc::channel(3);
        device.inbox = rx;
        for update in [
            Update::PairingQr(None),
            Update::PairingQr(Some("fresh".into())),
            Update::Closed {
                reason: 403,
                detail: String::new(),
            },
        ] {
            assert!(tx.try_send(update).is_ok());
        }
        let mut events = vec![];
        assert!(matches!(
            device
                .pair_loop(&settings, None, false, &mut |v| events.push(v))
                .await,
            Err(Failure::Closed(403, _))
        ));
        assert_eq!(
            events,
            [
                json!({"event":"disconnected","reason":408}),
                json!({"event":"qr","qr":"fresh"})
            ]
        );
        tokio::time::resume();
        device.shutdown().await;
    }
}
