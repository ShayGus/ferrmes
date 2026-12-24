//! Bold and italic text: which `*` belong together. It is the first half of `telegram_markdown.py` of Hermes.
//!
//! The rules are those of `CommonMark` with some changes for chats. A run such as `***` can open or close more than one
//! style, and signs without a partner stay as they are. All places are bytes.

use std::{collections::HashMap, mem};

use super::{code::runs, markdown::Hidden};
use crate::gateway::python::is_space;

/// Stands for the `**` before a quote that a person can open, so that no other `**` pairs with it.
pub(super) const OPEN_QUOTE: &str = "\0EQ\0";

/// So many open runs can end at one address.
pub(super) const LOOKBACK: usize = 8;

/// A pair of one `*` is italic, and a pair of two is bold.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Bold,
    Italic,
}

impl Style {
    const ALL: [Self; 2] = [Self::Bold, Self::Italic];

    const fn sign(self) -> &'static str {
        match self {
            Self::Bold => "*",
            Self::Italic => "_",
        }
    }
}

/// A run of `*`.
pub(super) struct Run {
    start: usize,
    end: usize,
    /// A run opens before a letter, and it closes after one.
    pub(super) can_open: bool,
    can_close: bool,
    /// How many `*` have no partner.
    pub(super) left: usize,
    opens: Vec<Style>,
    closes: Vec<Style>,
}

impl Run {
    /// `None` when the only `*` has a `\` before it.
    pub(super) fn at(text: &str, mut start: usize, end: usize) -> Option<Self> {
        if is_escaped(text, start) {
            start += 1;
        }
        let is_letter = |letter: Option<char>| letter.is_some_and(|letter| !is_space(letter));
        (start < end).then(|| Self {
            start,
            end,
            can_open: is_letter(text[end..].chars().next()),
            can_close: is_letter(text[..start].chars().next_back()),
            left: end - start,
            opens: Vec::new(),
            closes: Vec::new(),
        })
    }

    const fn len(&self) -> usize {
        self.end - self.start
    }

    /// The rule of three: `**2*3` is no pair, because a run that can do both needs a length that fits.
    fn refuses(&self, closer: &Self) -> bool {
        (self.can_close || closer.can_open)
            && (self.len() + closer.len()).is_multiple_of(3)
            && !(self.len().is_multiple_of(3) && closer.len().is_multiple_of(3))
    }
}

/// Whether the letter has an odd number of `\` before it.
pub(super) fn is_escaped(text: &str, place: usize) -> bool {
    let before = text.as_bytes()[..place].iter().rev();
    before.take_while(|byte| **byte == b'\\').count() % 2 == 1
}

fn begins_quote(text: &str, start: usize) -> bool {
    let line = &text[start..];
    line.starts_with('>')
        || line
            .strip_prefix(OPEN_QUOTE)
            .is_some_and(|line| line.starts_with('>'))
}

/// Whether a line break between these places is the edge of a quote. Telegram ends the quote there, and refuses a style
/// that is still open.
pub(super) fn crosses_quote(text: &str, start: usize, end: usize) -> bool {
    let line_start = text[..start].rfind('\n').map_or(0, |place| place + 1);
    let breaks = text[start..end].match_indices('\n');
    let mut line_start = line_start;
    for (place, _) in breaks {
        let place = start + place;
        if begins_quote(text, line_start) || begins_quote(text, place + 1) {
            return true;
        }
        line_start = place + 1;
    }
    false
}

/// The places where a style must end.
struct Edges {
    breaks: Vec<usize>,
    /// The line breaks before an empty line.
    paragraphs: Vec<usize>,
    quotes: Vec<usize>,
}

impl Edges {
    fn of(text: &str) -> Self {
        let breaks: Vec<usize> = text.match_indices('\n').map(|(place, _)| place).collect();
        let is_end = |place: &&usize| text[**place + 1..].starts_with('\n');
        let mut line_start = 0;
        let is_quote = |place: &&usize| {
            let start = mem::replace(&mut line_start, **place + 1);
            begins_quote(text, start) || begins_quote(text, **place + 1)
        };
        Self {
            paragraphs: breaks.iter().filter(is_end).copied().collect(),
            quotes: breaks.iter().filter(is_quote).copied().collect(),
            breaks,
        }
    }

    fn allow(&self, opener: &Run, closer: &Run) -> bool {
        let is_before = |edges: &[usize], size: usize| {
            let next = edges.get(edges.partition_point(|edge| *edge < opener.end));
            next.is_some_and(|edge| edge + size <= closer.start)
        };
        if opener.left >= 2 && closer.left >= 2 {
            !is_before(&self.paragraphs, 2) && !is_before(&self.quotes, 1)
        } else {
            !is_before(&self.breaks, 1)
        }
    }
}

/// The part of the state that a trial changes.
pub(super) struct Undo {
    lowest: usize,
    stack: Vec<usize>,
    doubles: Vec<Option<usize>>,
    left: Vec<usize>,
    bottoms: HashMap<(usize, bool), usize>,
}

/// Looks for the partner of each run, from the left to the right.
pub(super) struct Pairing {
    pub(super) runs: Vec<Run>,
    edges: Edges,
    /// The runs that can still find a partner.
    stack: Vec<usize>,
    /// For each place in the stack: the nearest place at or below it whose run has two `*` left.
    doubles: Vec<Option<usize>>,
    /// How far down a search without a result went, for each kind of run. The next search ends there.
    bottoms: HashMap<(usize, bool), usize>,
}

impl Pairing {
    pub(super) fn new(text: &str) -> Self {
        Self {
            runs: Vec::new(),
            edges: Edges::of(text),
            stack: Vec::new(),
            doubles: Vec::new(),
            bottoms: HashMap::new(),
        }
    }

    /// Takes the next run, and gives the runs that it closes.
    pub(super) fn feed(&mut self, mut run: Run) -> Vec<usize> {
        let closed = self.close(&mut run, 0, true);
        let index = self.runs.len();
        if run.left > 0 && run.can_open {
            let double = if run.left >= 2 {
                Some(self.stack.len())
            } else {
                self.doubles.last().copied().flatten()
            };
            self.stack.push(index);
            self.doubles.push(double);
        }
        self.runs.push(run);
        closed
    }

    /// The runs that this one closes. [`Self::undo`] takes the change back.
    pub(super) fn attempt(&mut self, run: &mut Run) -> (Vec<usize>, Undo) {
        let lowest = self.stack.len().saturating_sub(LOOKBACK);
        let stack = self.stack[lowest..].to_vec();
        let undo = Undo {
            lowest,
            left: stack.iter().map(|index| self.runs[*index].left).collect(),
            stack,
            doubles: self.doubles[lowest..].to_vec(),
            bottoms: self.bottoms.clone(),
        };
        (self.close(run, lowest, false), undo)
    }

    pub(super) fn undo(&mut self, undo: Undo) {
        for (index, left) in undo.stack.iter().zip(&undo.left) {
            self.runs[*index].left = *left;
        }
        self.cut(undo.lowest);
        self.stack.extend(undo.stack);
        self.doubles.extend(undo.doubles);
        self.bottoms = undo.bottoms;
    }

    fn cut(&mut self, keep: usize) {
        self.stack.truncate(keep);
        self.doubles.truncate(keep);
    }

    fn close(&mut self, run: &mut Run, lowest: usize, is_real: bool) -> Vec<usize> {
        let mut closed = Vec::new();
        while run.can_close && run.left > 0 && self.stack.len() > lowest {
            let Some(depth) = self.opener(run, lowest) else {
                break;
            };
            self.cut(depth + 1); // the runs between the two stay as they are
            let index = self.stack[depth];
            let opener = &mut self.runs[index];
            let style = if opener.left >= 2 && run.left >= 2 {
                Style::Bold
            } else {
                Style::Italic
            };
            closed.push(index);
            if is_real {
                opener.opens.push(style);
                run.closes.push(style);
            }
            let count = if style == Style::Bold { 2 } else { 1 };
            opener.left -= count;
            run.left -= count;
            match opener.left {
                0 => self.cut(depth),
                1 => {
                    self.doubles[depth] =
                        depth.checked_sub(1).and_then(|below| self.doubles[below]);
                }
                _ => {}
            }
        }
        closed
    }

    /// The place in the stack of the run that this one closes: the nearest one that fits. But a `**` goes past single
    /// `*` to another `**`, so that `**rm -rf *.tmp**` is bold.
    fn opener(&mut self, closer: &Run, lowest: usize) -> Option<usize> {
        let kind = (closer.len() % 3, closer.can_open);
        let floor = self.bottoms.get(&kind).copied();
        let mut is_complete = lowest == 0;
        let mut nearest = None;
        for depth in (lowest..self.stack.len()).rev() {
            if floor.is_some_and(|floor| self.stack[depth] <= floor) {
                is_complete = true;
                break;
            }
            if !self.runs[self.stack[depth]].refuses(closer) {
                nearest = Some(depth);
                break;
            }
        }
        let Some(nearest) = nearest else {
            if is_complete && let Some(top) = self.stack.last() {
                self.bottoms.insert(kind, *top);
            }
            return None;
        };
        let run_at = |depth: usize| &self.runs[self.stack[depth]];
        let mut double = None;
        if closer.len() == 2
            && closer.left == 2
            && run_at(nearest).left < 2
            && let Some(below) = self.doubles[nearest]
        {
            if below < lowest {
                return None;
            }
            double = (!run_at(below).refuses(closer)).then_some(below);
        }
        let mut found = double.into_iter().chain([nearest]);
        found.find(|depth| self.edges.allow(run_at(*depth), closer))
    }
}

/// The text with the bold and italic signs of Telegram. Each part with a style is hidden, so that no later step changes
/// it.
pub(super) fn with_styles(text: &str, hidden: &mut Hidden) -> String {
    let mut pairing = Pairing::new(text);
    // The end of the text before each run.
    let mut parts = Vec::new();
    let mut done = 0;
    for place in runs(text, b'*') {
        if let Some(run) = Run::at(text, place.start, place.end) {
            parts.push(&text[done..run.start]);
            done = run.end;
            pairing.feed(run);
        }
    }
    let mut result = String::with_capacity(text.len());
    // The part with a style that is open now.
    let mut open: Option<String> = None;
    let mut depth = [0_usize; 2];
    for (part, run) in parts.into_iter().zip(&pairing.runs) {
        add(&mut result, &mut open, part);
        let (closes, opens) = signs(run, depth);
        for style in closes {
            let depth = &mut depth[style as usize];
            *depth -= 1;
            if *depth == 0
                && let Some(open) = &mut open
            {
                open.push_str(style.sign());
            }
        }
        if depth == [0, 0]
            && let Some(part) = open.take()
        {
            result += &hidden.hide(part);
        }
        add(&mut result, &mut open, &"*".repeat(run.left));
        for style in opens {
            let open = open.get_or_insert_default();
            if depth[style as usize] == 0 {
                open.push_str(style.sign());
            }
            depth[style as usize] += 1;
        }
    }
    add(&mut result, &mut open, &text[done..]);
    result
}

fn add(result: &mut String, open: &mut Option<String>, part: &str) {
    match open {
        Some(open) => open.push_str(&super::markdown::escaped(part)),
        None => result.push_str(part),
    }
}

/// The styles that a run closes, the inner one first, and those that it opens, the outer one first. A style that ends
/// and begins again at the same run just goes on, because Telegram reads `__` as underlined.
fn signs(run: &Run, depth: [usize; 2]) -> (Vec<Style>, Vec<Style>) {
    let mut closes = run.closes.clone();
    let mut opens: Vec<Style> = run.opens.iter().rev().copied().collect();
    for style in Style::ALL {
        let count = closes.iter().filter(|closed| **closed == style).count();
        if closes.last() == Some(&style)
            && opens.first() == Some(&style)
            && count == depth[style as usize]
        {
            closes.retain({
                let mut is_first = true;
                move |closed| *closed != style || !mem::take(&mut is_first)
            });
            opens.remove(0);
        }
    }
    (closes, opens)
}
