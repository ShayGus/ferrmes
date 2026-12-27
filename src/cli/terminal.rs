//! What the person sees and answers while a command works.
//!
//! The texts are from Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{
    io::{self, IsTerminal as _, Write as _},
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
};

use tokio::{
    signal::unix::{SignalKind, signal},
    sync::Notify,
};

const WORKS: u8 = 0;
const ASKS: u8 = 1;
/// The work looks at the wish of the person itself.
const LISTENS: u8 = 2;
const STOPS: u8 = 3;
/// The exit code of a command that Ctrl-C ended.
pub(super) const INTERRUPTED: u8 = 130;

/// A question or a long work that Ctrl-C can stop.
#[derive(Clone, Default)]
pub(super) struct Terminal(Arc<State>);

#[derive(Default)]
struct State {
    work: AtomicU8,
    stop: Notify,
}

/// How a command goes on after a question without a yes.
#[derive(Clone, Copy)]
pub(super) struct Question<'a> {
    pub(super) text: &'a str,
    pub(super) declined: &'static str,
    /// The option that runs the command without a question. Without one, only a person can answer.
    pub(super) unattended: Option<&'static str>,
}

impl Terminal {
    /// Runs the work of a command on a thread of its own, because it waits for the disk and for the person. Ctrl-C ends the
    /// command at once, but a work that listens ends itself at its next good moment.
    pub(super) async fn run(work: impl FnOnce(&Self) -> u8 + Send + 'static) -> ExitCode {
        let mut interrupts = match signal(SignalKind::interrupt()) {
            Ok(interrupts) => interrupts,
            Err(error) => {
                eprintln!("ferrmes: {error}");
                return ExitCode::FAILURE;
            }
        };
        let terminal = Self::default();
        let mut work = tokio::task::spawn_blocking({
            let terminal = terminal.clone();
            move || work(&terminal)
        });
        loop {
            tokio::select! {
                code = &mut work => {
                    return match code {
                        Ok(code) => code.into(),
                        Err(error) => {
                            eprintln!("ferrmes: {error}");
                            ExitCode::FAILURE
                        }
                    };
                }
                Some(()) = interrupts.recv() => {
                    match terminal.0.work.swap(STOPS, Ordering::SeqCst) {
                        LISTENS => {}
                        // The work closes its file and ends.
                        ASKS => terminal.0.stop.notify_one(),
                        _ => return INTERRUPTED.into(),
                    }
                }
            }
        }
    }

    /// From now on, the work asks [`must_stop`](Self::must_stop) again and again.
    pub(super) fn listen(&self) {
        self.0.work.store(LISTENS, Ordering::SeqCst);
    }

    /// Whether the person pressed Ctrl-C.
    pub(super) fn must_stop(&self) -> bool {
        self.0.work.load(Ordering::SeqCst) == STOPS
    }

    /// Asks the person. The error is the exit code of the command.
    pub(super) fn ask(&self, question: Question<'_>) -> Result<(), u8> {
        // First this: Ctrl-C can come as soon as the person sees the question.
        self.0.work.store(ASKS, Ordering::SeqCst);
        print!("{}", question.text);
        io::stdout().flush().ok();
        // Nobody can stop a read of the terminal, so it has a thread of its own.
        let read = tokio::task::spawn_blocking(|| {
            let mut answer = Vec::new();
            io::BufRead::read_until(&mut io::stdin().lock(), b'\n', &mut answer).map(|_| answer)
        });
        let answer = tokio::runtime::Handle::current().block_on(async {
            tokio::select! {
                answer = read => Some(answer),
                () = self.0.stop.notified() => None,
            }
        });
        let was_stopped = self.0.work.swap(WORKS, Ordering::SeqCst) == STOPS;
        let Some(answer) = answer.filter(|_| !was_stopped) else {
            println!("\nInterrupted; nothing was changed.");
            return Err(INTERRUPTED);
        };
        let answer = answer
            .map_err(io::Error::other)
            .flatten()
            .unwrap_or_default();
        if answer.is_empty() {
            println!();
            if !io::stdin().is_terminal() {
                let hint = question.unattended.map_or_else(
                    || " Run it from an interactive terminal.".to_owned(),
                    |option| format!(" Pass {option} to run it unattended."),
                );
                println!("No answer on a non-interactive stdin; nothing was changed.{hint}");
                return Err(1);
            }
        }
        let answer = String::from_utf8_lossy(&answer).trim().to_lowercase();
        if answer == "y" || answer == "yes" {
            Ok(())
        } else {
            println!("{}", question.declined);
            Err(0)
        }
    }
}

/// Python writes `1,234,567`.
pub(super) fn with_commas(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}
