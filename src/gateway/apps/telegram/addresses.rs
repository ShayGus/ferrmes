//! Where an address in a text ends, when signs of a style come after it. It is the part `_UrlEmphasisScan` of
//! `telegram_markdown.py` of Hermes.
//!
//! In `**https://a.b/c**`, the last `**` ends the bold text and is no part of the address. A run of signs in an address
//! only ends a style that began before the address and that nothing in the text after it ends. All places are bytes.

use std::{collections::HashMap, iter};

use super::{
    markdown::{Hidden, escaped},
    stars::{LOOKBACK, Pairing, Run, Undo, is_escaped},
};
use crate::gateway::pattern::{Pattern, place};

static ADDRESS: Pattern = Pattern::new(r"\b[a-z][a-z0-9+.-]*://[^\s<>\x00]+", "i");

/// How many bytes belong to the address. Signs of a sentence at its end do not, and a `)` only when it has a `(`.
fn length(address: &str) -> usize {
    let count = |sign| address.bytes().filter(|byte| *byte == sign).count();
    let (closed, opened) = (count(b')'), count(b'('));
    let mut too_many = closed.saturating_sub(opened);
    let is_outside = |byte: &u8| match byte {
        b')' if too_many > 0 => {
            too_many -= 1;
            true
        }
        byte => b".,;:!?'\"".contains(byte),
    };
    address.len() - address.bytes().rev().take_while(is_outside).count()
}

fn text_follows(address: &str, end: usize) -> bool {
    let next = address[end..].chars().next();
    next.is_none_or(|next| !next.is_ascii() || ".,;:!?'\")]}".contains(next))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Pair {
    /// `~~`
    Struck,
    /// `||`
    Hidden,
}

impl Pair {
    fn at(text: &str) -> Option<Self> {
        if text.starts_with("~~") {
            Some(Self::Struck)
        } else {
            text.starts_with("||").then_some(Self::Hidden)
        }
    }
}

#[derive(Clone, Copy)]
enum Mark {
    Pair(Pair),
    /// The number of the run of `*`.
    Stars(usize),
}

/// A place in an address where a style can end.
struct End {
    is_open: bool,
    /// The start of the address.
    address: usize,
    place: usize,
}

struct Opener {
    mark: Mark,
    is_alive: bool,
    close: Option<usize>,
    /// The end in the address would take all its signs.
    is_spent: bool,
}

struct Scan<'t> {
    text: &'t str,
    openers: Vec<Opener>,
    ends: Vec<End>,
    stack: Vec<usize>,
    pairs: HashMap<Pair, Vec<usize>>,
    /// Runs of `*` that end with the line. Bold text can go on in the next line.
    single: Vec<usize>,
    stars: Pairing,
    of_run: HashMap<usize, usize>,
    /// The start of an address, and the end of the part that stays an address.
    found: HashMap<usize, usize>,
}

impl<'t> Scan<'t> {
    fn new(text: &'t str) -> Self {
        Self {
            text,
            openers: Vec::new(),
            ends: Vec::new(),
            stack: Vec::new(),
            pairs: HashMap::new(),
            single: Vec::new(),
            stars: Pairing::new(text),
            of_run: HashMap::new(),
            found: HashMap::new(),
        }
    }

    /// The text between two addresses.
    fn prose(&mut self, start: usize, end: usize) {
        let mut at = start;
        while at < end {
            let rest = &self.text[at..end];
            let sign = rest.as_bytes()[0];
            let count = rest.bytes().take_while(|byte| *byte == sign).count();
            at += match sign {
                b'\n' => {
                    if count > 1 {
                        self.release_all();
                    } else {
                        self.release_line();
                    }
                    count
                }
                b'*' => {
                    self.star_run(at, at + count);
                    count
                }
                _ => match Pair::at(rest) {
                    Some(pair) => {
                        if !self.text[..at].ends_with('\\') {
                            self.pair(pair);
                        }
                        2
                    }
                    None => rest.chars().next().map_or(1, char::len_utf8),
                },
            };
        }
    }

    fn star_run(&mut self, start: usize, end: usize) {
        let Some(run) = Run::at(self.text, start, end) else {
            return;
        };
        let (index, can_open) = (self.stars.runs.len(), run.can_open);
        for closed in self.stars.feed(run) {
            let opener = self.of_run[&closed];
            if !self.openers[opener].is_alive {
                continue;
            }
            self.unwind(opener);
            let is_done = self.stars.runs[closed].left == 0;
            let found = &mut self.openers[opener];
            // The text closed what the address would close.
            if let Some(end) = found.close
                && (is_done || !found.is_spent)
            {
                self.ends[end].is_open = false;
            }
            if is_done {
                found.is_alive = false;
                self.stack.pop();
            } else {
                self.file(opener, closed);
            }
        }
        if self.stars.runs[index].left > 0 && can_open {
            let opener = self.open(Mark::Stars(index));
            self.of_run.insert(index, opener);
            self.file(opener, index);
        }
    }

    fn open(&mut self, mark: Mark) -> usize {
        let opener = self.openers.len();
        self.openers.push(Opener {
            mark,
            is_alive: true,
            close: None,
            is_spent: false,
        });
        self.stack.push(opener);
        opener
    }

    fn file(&mut self, opener: usize, run: usize) {
        if self.stars.runs[run].left != 2 {
            self.single.push(opener);
        }
    }

    /// Ends everything that began after this one.
    fn unwind(&mut self, target: usize) {
        while let Some(top) = self.stack.pop_if(|top| *top != target) {
            self.release(top);
        }
    }

    fn pair(&mut self, pair: Pair) {
        let same = self.pairs.entry(pair).or_default();
        while same
            .pop_if(|opener| !self.openers[*opener].is_alive)
            .is_some()
        {}
        if let Some(target) = same.pop() {
            self.unwind(target);
            self.stack.pop();
            let found = &mut self.openers[target];
            found.is_alive = false;
            if let Some(end) = found.close {
                self.ends[end].is_open = false;
            }
        } else {
            let opener = self.open(Mark::Pair(pair));
            self.pairs.entry(pair).or_default().push(opener);
        }
    }

    /// An address: the first run of signs that ends open styles can be its end.
    fn address(&mut self, start: usize, address: &str) {
        let is_sign = |byte: u8| matches!(byte, b'*' | b'~' | b'|');
        let bytes = address.as_bytes();
        let mut at = 0;
        while let Some(length) = bytes[at..].iter().position(|byte| is_sign(*byte)) {
            let first = at + length;
            let run = bytes[first..].iter().take_while(|byte| is_sign(**byte));
            at = first + run.count();
            if !text_follows(address, at) {
                continue;
            }
            // A sign with a `\` before it belongs to the address.
            let first = first + usize::from(is_escaped(address, first));
            if first == at {
                continue;
            }
            let openers = self.innermost(start + first, &address[first..at]);
            if !openers.is_empty() {
                let end = self.ends.len();
                self.ends.push(End {
                    is_open: true,
                    address: start,
                    place: start + self::length(&address[..first]),
                });
                for opener in openers {
                    self.openers[opener].close = Some(end);
                }
                return;
            }
        }
    }

    /// The open styles that this run closes exactly, the inner one first, or none.
    fn innermost(&mut self, at: usize, run: &str) -> Vec<usize> {
        while (self.stack)
            .pop_if(|top| !self.openers[*top].is_alive)
            .is_some()
        {}
        let mut undo = Vec::new();
        let taken = self.closed_by(at, run, &mut undo).unwrap_or_default();
        for opener in &taken {
            let is_spent = match self.openers[*opener].mark {
                Mark::Pair(_) => true,
                Mark::Stars(index) => self.stars.runs[index].left == 0,
            };
            self.openers[*opener].is_spent = is_spent;
        }
        for undo in undo.into_iter().rev() {
            self.stars.undo(undo);
        }
        taken
    }

    fn closed_by(&mut self, at: usize, run: &str, undo: &mut Vec<Undo>) -> Option<Vec<usize>> {
        let live = self.stack.iter().rev().take(LOOKBACK).copied();
        let live: Vec<usize> = live
            .filter(|opener| self.openers[*opener].is_alive)
            .collect();
        let (mut taken, mut done, mut reach) = (Vec::new(), 0, 0);
        while done < run.len() {
            let rest = &run[done..];
            let stars = rest.len() - rest.trim_start_matches('*').len();
            let closed = if stars > 0 {
                let mut stars_here = Run::at(self.text, at + done, at + done + stars)?;
                let (pairs, before) = self.stars.attempt(&mut stars_here);
                undo.push(before);
                done += stars;
                if stars_here.left > 0 && done < run.len() {
                    return None;
                }
                let mut closed: Vec<usize> = Vec::new();
                for opener in pairs.iter().map(|run| self.of_run[run]) {
                    if !closed.contains(&opener) {
                        closed.push(opener);
                    }
                }
                closed
            } else {
                let next = *live.get(reach)?;
                let Mark::Pair(pair) = self.openers[next].mark else {
                    return None;
                };
                if Pair::at(rest) != Some(pair) {
                    return None;
                }
                done += 2;
                vec![next]
            };
            let is_free = |opener: &usize| {
                self.openers[*opener].close.is_none()
                    && live.get(reach..).is_some_and(|live| live.contains(opener))
            };
            if closed.is_empty() || !closed.iter().all(is_free) {
                return None;
            }
            let is_part = |opener: &usize| match self.openers[*opener].mark {
                Mark::Pair(_) => false,
                Mark::Stars(index) => self.stars.runs[index].left > 0,
            };
            if done < run.len() && closed.iter().any(is_part) {
                return None;
            }
            let deepest = live.iter().rposition(|opener| closed.contains(opener));
            reach = deepest.map_or(reach, |deepest| deepest + 1);
            taken.extend(closed);
        }
        Some(taken)
    }

    /// Nothing in the text ends this style, so it ends in the address, if it can.
    fn release(&mut self, opener: usize) {
        let opener = &mut self.openers[opener];
        if opener.is_alive
            && let Some(end) = opener.close.map(|end| &self.ends[end])
            && end.is_open
        {
            self.found.entry(end.address).or_insert(end.place);
        }
        opener.is_alive = false;
    }

    fn release_line(&mut self) {
        let mut ended = Vec::new();
        for pair in [Pair::Struck, Pair::Hidden] {
            ended.extend(self.pairs.remove(&pair).unwrap_or_default());
        }
        for opener in std::mem::take(&mut self.single) {
            if let Mark::Stars(run) = self.openers[opener].mark
                && self.stars.runs[run].left != 2
            {
                ended.push(opener);
            }
        }
        for opener in ended {
            self.release(opener);
        }
    }

    fn release_all(&mut self) {
        for opener in std::mem::take(&mut self.stack) {
            self.release(opener);
        }
        self.pairs.clear();
        self.single.clear();
    }
}

/// The text without its addresses. They are hidden, so that a `*` in an address stays.
pub(super) fn without_addresses(text: &str, hidden: &mut Hidden) -> String {
    let addresses: Vec<_> = ADDRESS.all(text).map(|found| place(&found)).collect();
    if addresses.is_empty() {
        return text.to_owned();
    }
    let mut scan = Scan::new(text);
    let mut done = 0;
    for address in &addresses {
        scan.prose(done, address.start);
        scan.address(address.start, &text[address.clone()]);
        done = address.end;
    }
    scan.prose(done, text.len());
    scan.release_all();
    let (mut result, mut done) = (String::with_capacity(text.len()), 0);
    for address in addresses {
        let end = scan.found.get(&address.start).copied();
        let end = end.unwrap_or_else(|| address.start + length(&text[address.clone()]));
        result += &text[done..address.start];
        result += &hidden.hide(escaped(&text[address.start..end]));
        done = end;
    }
    result.extend(iter::once(&text[done..]));
    result
}
