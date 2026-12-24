//! The difference of two texts, line by line, as `difflib.unified_diff` of Python shows it.
//!
//! No crate gives the same lines. `similar` and `imara-diff` pair other lines, and `difflib` 0.4 drops the rare lines of
//! a text of 200 lines and more, where Python drops the frequent ones.

use std::{cmp::Ordering, collections::HashMap, ops::Range};

/// The number of the same lines around a change.
const AROUND: usize = 3;

/// A part of the first text and the part of the second text that stands for it.
#[derive(Clone, Debug, PartialEq)]
struct Step {
    is_same: bool,
    old: Range<usize>,
    new: Range<usize>,
}

/// The lines of the difference. Each line of the two texts has its line end. It is empty when both are the same.
pub fn unified_diff(old: &[&str], new: &[&str], from: &str, to: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for group in groups(steps(old, new)) {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        if lines.is_empty() {
            lines.extend([format!("--- {from}\n"), format!("+++ {to}\n")]);
        }
        let (old_place, new_place) = (
            place(first.old.start, last.old.end),
            place(first.new.start, last.new.end),
        );
        lines.push(format!("@@ -{old_place} +{new_place} @@\n"));
        for step in group {
            if step.is_same {
                lines.extend(old[step.old].iter().map(|line| format!(" {line}")));
            } else {
                lines.extend(old[step.old].iter().map(|line| format!("-{line}")));
                lines.extend(new[step.new].iter().map(|line| format!("+{line}")));
            }
        }
    }
    lines
}

/// Where the lines are, as the number of the first one and how many there are.
fn place(start: usize, end: usize) -> String {
    match end - start {
        1 => (start + 1).to_string(),
        0 => format!("{start},0"),
        count => format!("{},{count}", start + 1),
    }
}

/// The changes with the lines around them. Changes that are close to each other are in one group.
fn groups(mut steps: Vec<Step>) -> Vec<Vec<Step>> {
    if let Some(first) = steps.first_mut().filter(|step| step.is_same) {
        first.old.start = first.old.start.max(first.old.end.saturating_sub(AROUND));
        first.new.start = first.new.start.max(first.new.end.saturating_sub(AROUND));
    }
    if let Some(last) = steps.last_mut().filter(|step| step.is_same) {
        last.old.end = last.old.end.min(last.old.start + AROUND);
        last.new.end = last.new.end.min(last.new.start + AROUND);
    }
    let mut groups = vec![Vec::new()];
    for mut step in steps {
        if step.is_same && step.old.len() > 2 * AROUND {
            let end = Step {
                is_same: true,
                old: step.old.start..step.old.start + AROUND,
                new: step.new.start..step.new.start + AROUND,
            };
            if let Some(group) = groups.last_mut() {
                group.push(end);
            }
            groups.push(Vec::new());
            step.old.start = step.old.end - AROUND;
            step.new.start = step.new.end - AROUND;
        }
        if let Some(group) = groups.last_mut() {
            group.push(step);
        }
    }
    groups.retain(|group| group.iter().any(|step| !step.is_same));
    groups
}

/// The way from the first text to the second one.
fn steps(old: &[&str], new: &[&str]) -> Vec<Step> {
    let mut steps = Vec::new();
    let (mut at, mut by) = (0, 0);
    let mut blocks = blocks(old, new);
    blocks.push((old.len(), new.len(), 0));
    for (start, from, size) in blocks {
        if at < start || by < from {
            steps.push(Step {
                is_same: false,
                old: at..start,
                new: by..from,
            });
        }
        (at, by) = (start + size, from + size);
        if size > 0 {
            steps.push(Step {
                is_same: true,
                old: start..at,
                new: from..by,
            });
        }
    }
    steps
}

/// The parts that both texts have in the same order: the two places and the size of each.
fn blocks(old: &[&str], new: &[&str]) -> Vec<(usize, usize, usize)> {
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (place, line) in new.iter().enumerate() {
        places.entry(line).or_default().push(place);
    }
    if new.len() >= 200 {
        places.retain(|_, places| places.len() <= new.len() / 100 + 1);
    }
    let mut found = Vec::new();
    let mut parts = vec![(0..old.len(), 0..new.len())];
    while let Some((lines, others)) = parts.pop() {
        let (at, by, size) = longest(old, new, &lines, &others, &places);
        if size > 0 {
            found.push((at, by, size));
            parts.push((lines.start..at, others.start..by));
            parts.push((at + size..lines.end, by + size..others.end));
        }
    }
    found.sort_unstable();
    // Two parts that touch each other are one.
    let mut blocks: Vec<(usize, usize, usize)> = Vec::new();
    for (at, by, size) in found {
        match blocks.last_mut() {
            Some(last) if (last.0 + last.2, last.1 + last.2).cmp(&(at, by)) == Ordering::Equal => {
                last.2 += size;
            }
            _ => blocks.push((at, by, size)),
        }
    }
    blocks
}

/// The longest part that is in both ranges: its two places, and its size.
fn longest(
    old: &[&str],
    new: &[&str],
    lines: &Range<usize>,
    others: &Range<usize>,
    places: &HashMap<&str, Vec<usize>>,
) -> (usize, usize, usize) {
    let (mut at, mut by, mut size) = (lines.start, others.start, 0);
    // The size of the common part that ends at each place of the second text.
    let mut before: HashMap<usize, usize> = HashMap::new();
    for place in lines.clone() {
        let mut now = HashMap::new();
        let same = places.get(old[place]).into_iter().flatten();
        for &other in same.filter(|other| others.contains(other)) {
            let last = other.checked_sub(1).and_then(|other| before.get(&other));
            let new = last.copied().unwrap_or_default() + 1;
            now.insert(other, new);
            if new > size {
                (at, by, size) = (place + 1 - new, other + 1 - new, new);
            }
        }
        before = now;
    }
    // The frequent lines are not in `places`.
    while at > lines.start && by > others.start && old[at - 1] == new[by - 1] {
        (at, by, size) = (at - 1, by - 1, size + 1);
    }
    while at + size < lines.end && by + size < others.end && old[at + size] == new[by + size] {
        size += 1;
    }
    (at, by, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<&str> {
        text.split_inclusive('\n').collect()
    }

    /// The texts are from Python 3.14.
    #[test]
    fn a_change_has_the_lines_around_it() {
        let old: Vec<String> = (1..=30).map(|number| format!("line {number}\n")).collect();
        let mut new = old.clone();
        new[4] = "changed\n".into();
        new.remove(20);
        new.push("last\n".into());
        let (old, new): (Vec<_>, Vec<_>) = (
            old.iter().map(String::as_str).collect(),
            new.iter().map(String::as_str).collect(),
        );
        let wanted = "--- a/x\n+++ b/x\n@@ -2,7 +2,7 @@\n line 2\n line 3\n line 4\n-line 5\n+changed\n line 6\n \
                      line 7\n line 8\n@@ -18,7 +18,6 @@\n line 18\n line 19\n line 20\n-line 21\n line 22\n line 23\n \
                      line 24\n@@ -28,3 +27,4 @@\n line 28\n line 29\n line 30\n+last\n";
        assert_eq!(unified_diff(&old, &new, "a/x", "b/x").concat(), wanted);
    }

    #[test]
    fn a_new_file_and_a_deleted_file_start_at_zero() {
        let text = lines("one\ntwo\n");
        let made = unified_diff(&[], &text, "a/x", "b/x").concat();
        assert_eq!(made, "--- a/x\n+++ b/x\n@@ -0,0 +1,2 @@\n+one\n+two\n");
        let gone = unified_diff(&lines("one\n"), &[], "a/x", "b/x").concat();
        assert_eq!(gone, "--- a/x\n+++ b/x\n@@ -1 +0,0 @@\n-one\n");
        assert_eq!(unified_diff(&text, &text, "a/x", "b/x").concat(), "");
    }
}
