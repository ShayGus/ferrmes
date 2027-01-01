//! `difflib` of Python: which parts of two texts are the same.
//!
//! The answers of the tools show the choices of Python in a diff, in a hint and in the place of an edit. The crate
//! `difflib` keeps the common elements of a long text where Python drops them, so it gives other answers.

use std::{collections::HashMap, hash::Hash};

/// What to do with a part of the first sequence to get the second one. The ranges are `i1..i2` and `j1..j2` of Python.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tag {
    Equal,
    Replace,
    Delete,
    Insert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Opcode {
    pub(crate) tag: Tag,
    pub(crate) old: (usize, usize),
    pub(crate) new: (usize, usize),
}

/// `SequenceMatcher(None, old, new)`
pub(crate) struct SequenceMatcher<'t, T> {
    old: &'t [T],
    new: &'t [T],
    places: HashMap<&'t T, Vec<usize>>,
}

type Block = (usize, usize, usize);

impl<'t, T: Eq + Hash> SequenceMatcher<'t, T> {
    pub(crate) fn new(old: &'t [T], new: &'t [T]) -> Self {
        let mut places: HashMap<&T, Vec<usize>> = HashMap::new();
        for (at, element) in new.iter().enumerate() {
            places.entry(element).or_default().push(at);
        }
        if new.len() >= 200 {
            let most = new.len() / 100 + 1;
            places.retain(|_, places| places.len() <= most);
        }
        Self { old, new, places }
    }

    /// The longest part that is the same in both, without the common elements of a long sequence.
    pub(crate) fn longest_run(&self, old: (usize, usize), new: (usize, usize)) -> Block {
        let (mut best_old, mut best_new, mut best_size) = (old.0, new.0, 0);
        let mut lengths: HashMap<usize, usize> = HashMap::new();
        for at_old in old.0..old.1 {
            let mut next_lengths = HashMap::new();
            let places = self.places.get(&self.old[at_old]);
            for &at_new in places.into_iter().flatten() {
                if at_new < new.0 {
                    continue;
                }
                if at_new >= new.1 {
                    break;
                }
                let before = at_new.checked_sub(1).and_then(|at| lengths.get(&at));
                let size = before.copied().unwrap_or(0) + 1;
                next_lengths.insert(at_new, size);
                if size > best_size {
                    (best_old, best_new, best_size) = (at_old + 1 - size, at_new + 1 - size, size);
                }
            }
            lengths = next_lengths;
        }
        (best_old, best_new, best_size)
    }

    fn longest_match(&self, old: (usize, usize), new: (usize, usize)) -> Block {
        let (mut best_old, mut best_new, mut best_size) = self.longest_run(old, new);
        while best_old > old.0
            && best_new > new.0
            && self.old[best_old - 1] == self.new[best_new - 1]
        {
            (best_old, best_new, best_size) = (best_old - 1, best_new - 1, best_size + 1);
        }
        while best_old + best_size < old.1
            && best_new + best_size < new.1
            && self.old[best_old + best_size] == self.new[best_new + best_size]
        {
            best_size += 1;
        }
        (best_old, best_new, best_size)
    }

    fn matching_blocks(&self) -> Vec<Block> {
        let mut waiting = vec![((0, self.old.len()), (0, self.new.len()))];
        let mut found = Vec::new();
        while let Some((old, new)) = waiting.pop() {
            let (at_old, at_new, size) = self.longest_match(old, new);
            if size == 0 {
                continue;
            }
            found.push((at_old, at_new, size));
            if old.0 < at_old && new.0 < at_new {
                waiting.push(((old.0, at_old), (new.0, at_new)));
            }
            if at_old + size < old.1 && at_new + size < new.1 {
                waiting.push(((at_old + size, old.1), (at_new + size, new.1)));
            }
        }
        found.sort_unstable();
        let mut blocks: Vec<Block> = Vec::with_capacity(found.len() + 1);
        for (at_old, at_new, size) in found {
            match blocks.last_mut() {
                Some(last) if last.0 + last.2 == at_old && last.1 + last.2 == at_new => {
                    last.2 += size;
                }
                _ => blocks.push((at_old, at_new, size)),
            }
        }
        blocks.push((self.old.len(), self.new.len(), 0));
        blocks
    }

    /// `ratio()`
    pub(crate) fn ratio(&self) -> f64 {
        let length = self.old.len() + self.new.len();
        if length == 0 {
            return 1.0;
        }
        let same: usize = self.matching_blocks().iter().map(|block| block.2).sum();
        #[expect(clippy::cast_precision_loss, reason = "no text has 2^53 characters")]
        {
            2.0 * same as f64 / length as f64
        }
    }

    /// `get_opcodes()`
    pub(crate) fn opcodes(&self) -> Vec<Opcode> {
        let (mut at_old, mut at_new) = (0, 0);
        let mut codes = Vec::new();
        for (block_old, block_new, size) in self.matching_blocks() {
            let tag = match (at_old < block_old, at_new < block_new) {
                (true, true) => Some(Tag::Replace),
                (true, false) => Some(Tag::Delete),
                (false, true) => Some(Tag::Insert),
                (false, false) => None,
            };
            if let Some(tag) = tag {
                codes.push(Opcode {
                    tag,
                    old: (at_old, block_old),
                    new: (at_new, block_new),
                });
            }
            (at_old, at_new) = (block_old + size, block_new + size);
            if size > 0 {
                codes.push(Opcode {
                    tag: Tag::Equal,
                    old: (block_old, at_old),
                    new: (block_new, at_new),
                });
            }
        }
        codes
    }

    /// `get_grouped_opcodes(3)`
    fn grouped_opcodes(&self) -> Vec<Vec<Opcode>> {
        const AROUND: usize = 3;
        let mut codes = self.opcodes();
        if let Some(first) = codes.first_mut().filter(|code| code.tag == Tag::Equal) {
            first.old.0 = first.old.0.max(first.old.1.saturating_sub(AROUND));
            first.new.0 = first.new.0.max(first.new.1.saturating_sub(AROUND));
        }
        if let Some(last) = codes.last_mut().filter(|code| code.tag == Tag::Equal) {
            last.old.1 = last.old.1.min(last.old.0 + AROUND);
            last.new.1 = last.new.1.min(last.new.0 + AROUND);
        }
        let mut groups = Vec::new();
        let mut group = Vec::new();
        for mut code in codes {
            if code.tag == Tag::Equal && code.old.1 - code.old.0 > 2 * AROUND {
                group.push(Opcode {
                    old: (code.old.0, code.old.0 + AROUND),
                    new: (code.new.0, code.new.0 + AROUND),
                    ..code
                });
                groups.push(std::mem::take(&mut group));
                code.old.0 = code.old.1 - AROUND;
                code.new.0 = code.new.1 - AROUND;
            }
            group.push(code);
        }
        groups.push(group);
        groups.retain(|group| group.iter().any(|code| code.tag != Tag::Equal));
        groups
    }
}

/// `"".join(unified_diff(old, new, fromfile, tofile))`. Each line has its own end.
pub(crate) fn unified_diff(old: &[&str], new: &[&str], from_file: &str, to_file: &str) -> String {
    let mut diff = String::new();
    for group in SequenceMatcher::new(old, new).grouped_opcodes() {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        if diff.is_empty() {
            diff = format!("--- {from_file}\n+++ {to_file}\n");
        }
        let old_range = line_range(first.old.0, last.old.1);
        let new_range = line_range(first.new.0, last.new.1);
        diff.extend(["@@ -", &old_range, " +", &new_range, " @@\n"]);
        let mut push = |sign: char, lines: &[&str]| {
            for line in lines {
                diff.push(sign);
                diff.push_str(line);
            }
        };
        for code in group {
            let (removed, added) = (&old[code.old.0..code.old.1], &new[code.new.0..code.new.1]);
            if code.tag == Tag::Equal {
                push(' ', removed);
            } else {
                push('-', removed);
                push('+', added);
            }
        }
    }
    diff
}

/// `get_close_matches`: at most `most` of the options that are like the word, the best ones first.
pub fn close_matches<'o>(
    word: &str,
    options: impl IntoIterator<Item = &'o str>,
    most: usize,
    cutoff: f64,
) -> Vec<&'o str> {
    let word: Vec<char> = word.chars().collect();
    let like = options.into_iter().filter_map(|option| {
        let signs: Vec<char> = option.chars().collect();
        let ratio = SequenceMatcher::new(&signs, &word).ratio();
        (ratio >= cutoff).then_some((ratio, option))
    });
    let mut like: Vec<_> = like.collect();
    like.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(a.1)));
    like.truncate(most);
    like.into_iter().map(|(_, option)| option).collect()
}

/// `_format_range_unified(start, stop)`
fn line_range(start: usize, stop: usize) -> String {
    match stop - start {
        0 => format!("{start},0"),
        1 => (start + 1).to_string(),
        length => format!("{},{length}", start + 1),
    }
}
