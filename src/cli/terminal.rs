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

const WORKS: u8 = 0;
const ASKS: u8 = 1;
/// The work looks at the wish of the person itself.
const LISTENS: u8 = 2;
const STOPS: u8 = 3;

/// A question or a long work that Ctrl-C can stop.
#[derive(Clone, Default)]
pub(super) struct Terminal(Arc<AtomicU8>);

/// How a command goes on after a question without a yes.
#[derive(Clone, Copy)]
pub(super) struct Question {
    pub(super) text: &'static str,
    pub(super) declined: &'static str,
    /// The option that runs the command without a question. Without one, only a person can answer.
    pub(super) unattended: Option<&'static str>,
}

impl Terminal {
    /// Runs the work of a command on a thread of its own, because it waits for the disk and for the person. Ctrl-C ends the
    /// command at once, but a work that listens ends itself at its next good moment.
    pub(super) async fn run(work: impl FnOnce(&Self) -> u8 + Send + 'static) -> ExitCode {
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
                pressed = tokio::signal::ctrl_c() => {
                    if pressed.is_err() {
                        continue;
                    }
                    match terminal.0.swap(STOPS, Ordering::SeqCst) {
                        LISTENS => continue,
                        ASKS => println!("\nInterrupted; nothing was changed."),
                        _ => {}
                    }
                    return ExitCode::from(130);
                }
            }
        }
    }

    /// From now on, the work asks [`must_stop`](Self::must_stop) again and again.
    pub(super) fn listen(&self) {
        self.0.store(LISTENS, Ordering::SeqCst);
    }

    /// Whether the person pressed Ctrl-C.
    pub(super) fn must_stop(&self) -> bool {
        self.0.load(Ordering::SeqCst) == STOPS
    }

    /// Asks the person. The error is the exit code of the command.
    pub(super) fn ask(&self, question: Question) -> Result<(), u8> {
        print!("{}", question.text);
        io::stdout().flush().ok();
        self.0.store(ASKS, Ordering::SeqCst);
        let mut answer = Vec::new();
        let read = io::BufRead::read_until(&mut io::stdin().lock(), b'\n', &mut answer);
        self.0.store(WORKS, Ordering::SeqCst);
        if read.is_err() || answer.is_empty() {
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
