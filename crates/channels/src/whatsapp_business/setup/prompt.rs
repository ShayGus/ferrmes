//! How the setup reads an answer: a person can move the cursor in it, and nobody sees a secret.
//!
//! Ported from `line_input` in `hermes_cli/cli_output.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE) and from
//! `getpass` of Python.

use std::{
    fs::File,
    io::{self, Read, Write},
    os::fd::{AsFd as _, BorrowedFd},
};

use rustix::termios::{
    LocalModes, OptionalActions, SpecialCodeIndex, Termios, tcgetattr, tcsetattr,
};
use rustyline::{DefaultEditor, error::ReadlineError};

/// Where the answers come from. `None`: the person pressed Ctrl+C or Ctrl+D.
pub(super) trait Answers {
    fn line(&mut self, question: &str) -> io::Result<Option<String>>;
    fn secret(&mut self, question: &str) -> io::Result<Option<String>>;
}

pub(super) struct Terminal(DefaultEditor);

impl Terminal {
    pub(super) fn open() -> io::Result<Self> {
        DefaultEditor::new().map(Self).map_err(io::Error::other)
    }
}

impl Answers for Terminal {
    fn line(&mut self, question: &str) -> io::Result<Option<String>> {
        match self.0.readline(question) {
            Ok(answer) => Ok(Some(answer)),
            Err(ReadlineError::Eof | ReadlineError::Interrupted) => Ok(None),
            Err(ReadlineError::Io(error)) => Err(error),
            Err(error) => Err(io::Error::other(error)),
        }
    }

    fn secret(&mut self, question: &str) -> io::Result<Option<String>> {
        if let Ok(mut terminal) = File::options().read(true).write(true).open("/dev/tty") {
            write!(terminal, "{question}")?;
            terminal.flush()?;
            let hidden = Hidden::start(terminal.as_fd())?;
            let answer = until_enter(&terminal);
            drop(hidden);
            let answer = answer?;
            if answer.is_some() {
                writeln!(terminal)?;
            }
            return Ok(answer);
        }
        // Fallback when no controlling /dev/tty exists, matching Python getpass.unix_getpass.
        let mut stderr = io::stderr().lock();
        write!(stderr, "{question}")?;
        stderr.flush()?;
        let stdin_fd = io::stdin();
        let hidden = Hidden::start(stdin_fd.as_fd()).ok();
        let mut stdin = io::stdin().lock();
        let answer = until_enter(&mut stdin);
        drop(hidden);
        let answer = answer?;
        if answer.is_some() {
            writeln!(stderr)?;
        }
        Ok(answer)
    }
}

/// While this lives, the terminal shows nothing of what the person types.
struct Hidden<'a> {
    terminal: BorrowedFd<'a>,
    before: Termios,
}

impl<'a> Hidden<'a> {
    fn start(terminal: BorrowedFd<'a>) -> io::Result<Self> {
        let before = tcgetattr(terminal)?;
        let mut hidden = before.clone();
        // Without signals, Ctrl+C cannot end the program while the terminal is in this mode.
        hidden.local_modes -= LocalModes::ECHO | LocalModes::ICANON | LocalModes::ISIG;
        hidden.special_codes[SpecialCodeIndex::VMIN] = 1;
        hidden.special_codes[SpecialCodeIndex::VTIME] = 0;
        tcsetattr(terminal, OptionalActions::Flush, &hidden)?;
        Ok(Self { terminal, before })
    }
}

impl Drop for Hidden<'_> {
    fn drop(&mut self) {
        // The terminal is gone when this fails, so nobody is there who could read about it.
        tcsetattr(self.terminal, OptionalActions::Flush, &self.before).ok();
    }
}

/// The keys of a terminal without its own line editor: Enter, Backspace, Ctrl+U, Ctrl+C and Ctrl+D.
fn until_enter(mut keys: impl Read) -> io::Result<Option<String>> {
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match keys.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
        match byte[0] {
            b'\n' | b'\r' => return Ok(Some(String::from_utf8_lossy(&line).into_owned())),
            3 => return Ok(None),
            4 if line.is_empty() => return Ok(None),
            4 => {}
            8 | 127 => {
                let start_of_sign = |byte: &u8| byte & 0b1100_0000 != 0b1000_0000;
                line.truncate(line.iter().rposition(start_of_sign).unwrap_or_default());
            }
            21 => line.clear(),
            other => line.push(other),
        }
    }
    Ok((!line.is_empty()).then(|| String::from_utf8_lossy(&line).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::until_enter;

    #[test]
    fn the_keys_of_a_hidden_answer_work_as_in_a_terminal() {
        let typed = |keys: &str| until_enter(keys.as_bytes()).unwrap();
        for (keys, answer) in [
            ("EAA\nrest", Some("EAA")),
            ("wrong\u{15}EAä\u{7f}A\r", Some("EAA")),
            ("\u{7f}\n", Some("")),
            ("a\u{4}b\n", Some("ab")),
            ("\u{4}", None),
            ("EAA\u{3}\n", None),
            ("", None),
        ] {
            assert_eq!(typed(keys).as_deref(), answer, "{keys:?}");
        }
    }
}
