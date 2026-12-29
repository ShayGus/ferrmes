//! Answers for a program that asks its terminal something.
//!
//! No real terminal is behind the PTY of a program in the background, so the program would wait forever for an answer.
//! Copied from `terminal_backends/pty_query_responder.py` of Hermes Agent v1.0.8, which took it from `openai/codex`
//! (MIT and Apache-2.0, see `test-kit/HERMES-LICENSE`).

const ESCAPE: u8 = 0x1b;
const MAX_MODE_DIGITS: usize = 10;
/// The longest question: `ESC [ ? <digits> $ p`.
const MAX_LENGTH: usize = MAX_MODE_DIGITS + 5;

/// The size of the terminal.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Size {
    pub(crate) rows: u16,
    pub(crate) columns: u16,
}

/// Takes the questions out of the output. A question can come in two parts.
#[derive(Debug)]
pub(crate) struct Questions {
    size: Size,
    /// The start of a sequence that is not complete yet.
    pending: Vec<u8>,
}

/// A part of the output without its questions, and the bytes that the program waits for.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Answered {
    pub(crate) output: Vec<u8>,
    pub(crate) reply: Vec<u8>,
}

impl Questions {
    pub(crate) fn new(size: Size) -> Self {
        Self {
            size,
            pending: Vec::new(),
        }
    }

    pub(crate) fn answer(&mut self, bytes: &[u8]) -> Answered {
        let mut answered = Answered::default();
        for &byte in bytes {
            if self.pending.is_empty() && byte != ESCAPE {
                answered.output.push(byte);
                continue;
            }
            if byte == ESCAPE {
                answered.output.append(&mut self.pending);
            }
            self.pending.push(byte);
            if self.can_go_on() {
                continue;
            }
            match self.reply() {
                Some(reply) => answered.reply.extend(reply),
                None => answered.output.extend(&self.pending),
            }
            self.pending.clear();
        }
        answered
    }

    fn can_go_on(&self) -> bool {
        match self.pending.as_slice() {
            [_] | [_, b'['] => true,
            [_, b'[', .., last] => !(0x40..=0x7e).contains(last) && self.pending.len() < MAX_LENGTH,
            _ => false,
        }
    }

    fn reply(&self) -> Option<Vec<u8>> {
        let Size { rows, columns } = self.size;
        match self.pending.as_slice() {
            b"\x1b[5n" => Some(b"\x1b[0n".to_vec()),
            b"\x1b[18t" => Some(format!("\x1b[8;{rows};{columns}t").into_bytes()),
            // Nobody draws a screen here, so the cursor is always at its start.
            b"\x1b[6n" => Some(b"\x1b[1;1R".to_vec()),
            sequence => {
                let mode = sequence.strip_prefix(b"\x1b[?")?.strip_suffix(b"$p")?;
                let is_mode = (1..=MAX_MODE_DIGITS).contains(&mode.len())
                    && mode.iter().all(u8::is_ascii_digit);
                is_mode.then(|| [b"\x1b[?", mode, b";0$y"].concat())
            }
        }
    }

    /// The start of a sequence whose rest never came. It is output after all.
    pub(crate) fn finish(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.pending)
    }
}
