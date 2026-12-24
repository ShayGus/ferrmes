//! The changes between two texts, as `difflib.unified_diff` of Python writes them.
//!
//! The crate `similar` finds other changes than Python, and `difflib` 0.4 keeps the wrong lines of a text of 200 lines
//! and more. So the search is own code.

use std::{collections::HashMap, ops::Range};

/// A part that both texts have: where it begins in each text, and its number of lines.
type Same = (usize, usize, usize);

/// A step from the old text to the new one.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Step {
    is_same: bool,
    old: Range<usize>,
    new: Range<usize>,
}

/// The lines around a change that the text shows.
const AROUND: usize = 3;

/// `"\n".join(difflib.unified_diff(old, new, fromfile="previous", tofile="current", lineterm=""))`.
pub fn unified(old: &[&str], new: &[&str]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for group in groups(steps(old, new)) {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        if lines.is_empty() {
            lines.extend(["--- previous".to_owned(), "+++ current".to_owned()]);
        }
        let [from, to] = [
            shown(&(first.old.start..last.old.end)),
            shown(&(first.new.start..last.new.end)),
        ];
        lines.push(format!("@@ -{from} +{to} @@"));
        for step in &group {
            if step.is_same {
                lines.extend(old[step.old.clone()].iter().map(|line| format!(" {line}")));
                continue;
            }
            lines.extend(old[step.old.clone()].iter().map(|line| format!("-{line}")));
            lines.extend(new[step.new.clone()].iter().map(|line| format!("+{line}")));
        }
    }
    lines.join("\n")
}

/// The place of some lines, as the format `ed` writes it.
fn shown(lines: &Range<usize>) -> String {
    match lines.len() {
        1 => (lines.start + 1).to_string(),
        0 => format!("{},0", lines.start),
        count => format!("{},{count}", lines.start + 1),
    }
}

/// `SequenceMatcher.get_opcodes()`.
fn steps(old: &[&str], new: &[&str]) -> Vec<Step> {
    let mut steps = Vec::new();
    let (mut at, mut by) = (0, 0);
    for (a, b, size) in same_parts(old, new) {
        if at < a || by < b {
            steps.push(Step {
                is_same: false,
                old: at..a,
                new: by..b,
            });
        }
        (at, by) = (a + size, b + size);
        if size > 0 {
            steps.push(Step {
                is_same: true,
                old: a..at,
                new: b..by,
            });
        }
    }
    steps
}

/// `SequenceMatcher.get_grouped_opcodes()`: the changes that are near to each other are one group.
fn groups(mut steps: Vec<Step>) -> Vec<Vec<Step>> {
    if let Some(first) = steps.first_mut().filter(|step| step.is_same) {
        first.old.start = first.old.start.max(first.old.end.saturating_sub(AROUND));
        first.new.start = first.new.start.max(first.new.end.saturating_sub(AROUND));
    }
    if let Some(last) = steps.last_mut().filter(|step| step.is_same) {
        last.old.end = last.old.end.min(last.old.start + AROUND);
        last.new.end = last.new.end.min(last.new.start + AROUND);
    }
    let mut groups = Vec::new();
    let mut group = Vec::new();
    for mut step in steps {
        if step.is_same && step.old.len() > 2 * AROUND {
            group.push(Step {
                is_same: true,
                old: step.old.start..step.old.start + AROUND,
                new: step.new.start..step.new.start + AROUND,
            });
            groups.push(std::mem::take(&mut group));
            step.old.start = step.old.end - AROUND;
            step.new.start = step.new.end - AROUND;
        }
        group.push(step);
    }
    groups.push(group);
    groups.retain(|group| group.iter().any(|step| !step.is_same));
    groups
}

/// `SequenceMatcher.get_matching_blocks()`, with an empty part at the end.
fn same_parts(old: &[&str], new: &[&str]) -> Vec<Same> {
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (place, line) in new.iter().enumerate() {
        places.entry(line).or_default().push(place);
    }
    // Python leaves out the lines that a long text has often.
    if new.len() >= 200 {
        places.retain(|_, places| places.len() <= new.len() / 100 + 1);
    }
    let mut found = Vec::new();
    let mut open = vec![(0..old.len(), 0..new.len())];
    while let Some((in_old, in_new)) = open.pop() {
        let (a, b, size) = longest(old, new, &places, &in_old, &in_new);
        if size > 0 {
            found.push((a, b, size));
            open.push((in_old.start..a, in_new.start..b));
            open.push((a + size..in_old.end, b + size..in_new.end));
        }
    }
    found.sort_unstable();
    let mut parts: Vec<Same> = Vec::new();
    for (a, b, size) in found {
        match parts.last_mut() {
            Some((at, by, length)) if *at + *length == a && *by + *length == b => *length += size,
            _ => parts.push((a, b, size)),
        }
    }
    parts.push((old.len(), new.len(), 0));
    parts
}

/// The first of the longest parts that both texts have in these places.
fn longest(
    old: &[&str],
    new: &[&str],
    places: &HashMap<&str, Vec<usize>>,
    in_old: &Range<usize>,
    in_new: &Range<usize>,
) -> Same {
    let (mut a, mut b, mut size) = (in_old.start, in_new.start, 0);
    // The length of the same part that ends at a line of the new text.
    let mut before: HashMap<usize, usize> = HashMap::new();
    for at in in_old.clone() {
        let mut now = HashMap::new();
        let known = places.get(old[at]).into_iter().flatten().copied();
        for by in known.filter(|by| in_new.contains(by)) {
            let length = by.checked_sub(1).and_then(|by| before.get(&by));
            let length = length.copied().unwrap_or_default() + 1;
            now.insert(by, length);
            if length > size {
                (a, b, size) = (at + 1 - length, by + 1 - length, length);
            }
        }
        before = now;
    }
    // The lines that Python left out can make the part longer.
    while a > in_old.start && b > in_new.start && old[a - 1] == new[b - 1] {
        (a, b, size) = (a - 1, b - 1, size + 1);
    }
    while a + size < in_old.end && b + size < in_new.end && old[a + size] == new[b + size] {
        size += 1;
    }
    (a, b, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts are from Python 3.14.
    #[test]
    fn the_changes_are_the_ones_of_python() {
        let lines = |text: &'static str| text.split(' ').collect::<Vec<_>>();
        assert_eq!(unified(&lines("a b"), &lines("a b")), "");
        assert_eq!(
            unified(&[], &["new"]),
            "--- previous\n+++ current\n@@ -0,0 +1 @@\n+new"
        );
        assert_eq!(
            unified(
                &lines("a b c d e f g h i j k l m n o p"),
                &lines("a b x d e f g h i j k l m n p q")
            ),
            "--- previous\n+++ current\n@@ -1,6 +1,6 @@\n a\n b\n-c\n+x\n d\n e\n f\n@@ -12,5 +12,5 @@\n l\n m\n n\n-o\n \
             p\n+q"
        );
    }

    #[test]
    fn frequent_lines_of_a_long_text_do_not_begin_a_part() {
        let long: Vec<&str> = (0..300)
            .map(|place| if place % 7 == 0 { "rare" } else { "often" })
            .collect();
        let steps = steps(&long[1..], &long);
        assert!(!steps.is_empty());
        assert_eq!(steps.last().map(|step| step.new.end), Some(300));
    }
}
