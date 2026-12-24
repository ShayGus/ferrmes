//! How much two texts have in common, as `ratio` of Python's `difflib.SequenceMatcher` counts it.
//!
//! No crate gives this number. `similar` uses other methods, and `difflib` 0.4 keeps the frequent letters of a text of
//! 200 letters and more, where Python drops them.

use std::collections::HashMap;

/// The part of the letters that both texts have in the same order, from 0 to 1.
pub(super) fn ratio(one: &str, two: &str) -> f64 {
    let (one, two): (Vec<char>, Vec<char>) = (one.chars().collect(), two.chars().collect());
    let all = one.len() + two.len();
    if all == 0 {
        return 1.0;
    }
    let mut places: HashMap<char, Vec<usize>> = HashMap::new();
    for (place, letter) in two.iter().enumerate() {
        places.entry(*letter).or_default().push(place);
    }
    if two.len() >= 200 {
        places.retain(|_, places| places.len() <= two.len() / 100 + 1);
    }
    let mut same = 0;
    let mut parts = vec![(0, one.len(), 0, two.len())];
    while let Some((start, end, from, to)) = parts.pop() {
        let (at, by, size) = longest(&one[..end], &two[..to], (start, from), &places);
        if size > 0 {
            same += size;
            parts.extend([(start, at, from, by), (at + size, end, by + size, to)]);
        }
    }
    let number = |count| u32::try_from(count).map_or(f64::MAX, f64::from);
    2.0 * number(same) / number(all)
}

/// The longest part that is in both texts, from these places on: its two places, and its size.
fn longest(
    one: &[char],
    two: &[char],
    (start, from): (usize, usize),
    places: &HashMap<char, Vec<usize>>,
) -> (usize, usize, usize) {
    let (mut at, mut by, mut size) = (start, from, 0);
    // The size of the common part that ends at each place of the second text.
    let mut before: HashMap<usize, usize> = HashMap::new();
    for (place, letter) in one.iter().enumerate().skip(start) {
        let mut now = HashMap::new();
        for &other in places.get(letter).into_iter().flatten() {
            if other < from {
                continue;
            }
            if other >= two.len() {
                break;
            }
            let old = other.checked_sub(1).and_then(|other| before.get(&other));
            let new = old.copied().unwrap_or_default() + 1;
            now.insert(other, new);
            if new > size {
                (at, by, size) = (place + 1 - new, other + 1 - new, new);
            }
        }
        before = now;
    }
    // The frequent letters are not in `places`.
    while at > start && by > from && one[at - 1] == two[by - 1] {
        (at, by, size) = (at - 1, by - 1, size + 1);
    }
    while one
        .get(at + size)
        .is_some_and(|letter| two.get(by + size) == Some(letter))
    {
        size += 1;
    }
    (at, by, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers are from Python 3.14.
    #[test]
    fn the_number_is_the_one_of_python() {
        let long = "dog zebras and the more lazy quick over fox zebras jam lazy wait tea fox lazy the a for dog over \
                    wait over brown jumps more jumps jumps the the a a over over while seven a tea a over a wait while \
                    the zebras for over jumps dog brown seven while the seven brown while zebras while jam seven";
        let other = long
            .replace("zebras jam lazy wait", "zebras xylophone lazy wait")
            .replace("the the a a over", "the the a over")
            .replace("zebras for over", "zebras for quiz over");
        for (one, two, wanted) in [
            ("", "", 1.0),
            ("abcd", "bcde", 0.75),
            ("a", "b", 0.0),
            ("hello wörld", "hallo welt", 0.666_666_666_666_666_6),
            (long, &other, 0.697_435_897_435_897_4),
            (&other, long, 0.683_760_683_760_683_8),
        ] {
            assert!((ratio(one, two) - wanted).abs() < 1e-12, "{one} | {two}");
        }
    }
}
