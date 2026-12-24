//! The text of the buttons that show models. It is all of `telegram_picker_labels.py` of Hermes.
//!
//! A phone shows about 44 letters of a button. So the part that all names share goes, and a long name loses its
//! middle. Two buttons never have the same text.

use std::collections::HashMap;

use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    macros::{flow, plain},
};

const MOST: usize = 44;

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.telegram.telegram_picker_labels:shared_label_prefix",
        &[],
        |call, model_ids: Vec<String>| shared(&letters(&model_ids)).into_iter().collect::<String>()
    ),
    plain!(
        "plugins.platforms.telegram.telegram_picker_labels:model_button_label",
        &[],
        |call, model_id: String, prefix: String, suffix: String| {
            let prefix: Vec<char> = prefix.chars().collect();
            label(&model_id.chars().collect::<Vec<_>>(), &prefix, &suffix)
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_picker_labels:model_button_labels",
        |call, model_ids: Vec<String>| async {
            let suffix = Live::argument(call, "suffix_for");
            let words = suffix
                .made_by("builtins:map", (&suffix, &model_ids))
                .await?;
            let words: Vec<String> = suffix.function("builtins:list", [words]).await?;
            Ok::<_, HermesError>(labels(&model_ids, &words))
        }
    ),
];

type Letters = Vec<char>;

fn letters(names: &[String]) -> Vec<Letters> {
    names.iter().map(|name| name.chars().collect()).collect()
}

/// The size of the start that both names have.
fn same_start(a: &[char], b: &[char]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| a == b).count()
}

/// The start that all names share, up to a dot. It is empty when all names are short.
fn shared(names: &[Letters]) -> Letters {
    let Some((first, others)) = names.split_first() else {
        return Letters::new();
    };
    if others.is_empty() || names.iter().all(|name| name.len() <= MOST) {
        return Letters::new();
    }
    let size = others.iter().map(|name| same_start(first, name)).min();
    let common = &first[..size.unwrap_or(0)];
    let cut = common
        .iter()
        .rposition(|letter| *letter == '.')
        .map_or(0, |dot| dot + 1);
    // One name can be the start itself. It must not become empty.
    let cut = if names.iter().all(|name| name.len() > cut) {
        cut
    } else {
        0
    };
    first[..cut].to_vec()
}

fn with_suffix(name: &str, suffix: &str) -> String {
    if suffix.is_empty() {
        name.to_owned()
    } else {
        format!("{name} · {suffix}")
    }
}

/// The letters that the name can have next to its suffix. It is below zero for a very long suffix.
fn room(suffix: &str) -> isize {
    let size = |count: usize| isize::try_from(count).unwrap_or(isize::MAX);
    let used = if suffix.is_empty() {
        0
    } else {
        size(suffix.chars().count()) + 3
    };
    size(MOST) - used
}

/// `text[start:end]` of Python: a place below zero counts from the end.
fn slice(text: &[char], start: isize, end: Option<isize>) -> &[char] {
    let size = isize::try_from(text.len()).unwrap_or(isize::MAX);
    let place = |place: isize| {
        let place = if place < 0 { place + size } else { place };
        usize::try_from(place.clamp(0, size)).unwrap_or(0)
    };
    let (start, end) = (place(start), end.map_or(text.len(), place));
    text.get(start..end).unwrap_or_default()
}

fn text(letters: &[char]) -> String {
    letters.iter().collect()
}

fn size(text: &[char]) -> isize {
    isize::try_from(text.len()).unwrap_or(isize::MAX)
}

/// The name without the shared start. A long name loses its middle.
fn label(name: &[char], prefix: &[char], suffix: &str) -> String {
    let short = name.strip_prefix(prefix).unwrap_or(name);
    let short = short
        .rsplit(|letter| *letter == '/')
        .next()
        .unwrap_or(short);
    let room = room(suffix);
    if size(short) <= room {
        return with_suffix(&text(short), suffix);
    }
    let head = room.div_euclid(3).max(4);
    let (start, end) = (
        slice(short, 0, Some(head)),
        slice(short, -(room - head - 1), None),
    );
    with_suffix(&format!("{}…{}", text(start), text(end)), suffix)
}

/// The name in the given room, with the part that differs from the other names.
fn around_difference(name: &[char], others: &[&Letters], room: isize) -> String {
    if size(name) <= room {
        return text(name);
    }
    let same = others
        .iter()
        .map(|other| same_start(name, other))
        .max()
        .unwrap_or(0);
    let same = isize::try_from(same).unwrap_or(isize::MAX);
    if same < room - 4 {
        return text(slice(name, 0, Some(room - 1))) + "…";
    }
    let head = room.div_euclid(4).max(4);
    let start = (same - 4).max(head + 1);
    let mut body = slice(name, start, Some(start + room - head - 1)).to_vec();
    if start + size(&body) < size(name) {
        body.pop();
        body.push('…');
    }
    format!("{}…{}", text(slice(name, 0, Some(head))), text(&body))
}

/// The places of the labels that are not the only one with their text.
fn clashes(labels: &[String]) -> Vec<Vec<usize>> {
    let (mut groups, mut known) = (Vec::<Vec<usize>>::new(), HashMap::new());
    for (index, label) in labels.iter().enumerate() {
        let group = *known.entry(label).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[group].push(index);
    }
    groups.retain(|group| group.len() > 1);
    groups
}

/// The texts for all models of a list. They are the same on each page.
pub(super) fn labels(names: &[String], suffixes: &[String]) -> Vec<String> {
    let names = letters(names);
    let prefix = shared(&names);
    let of = |suffix: Option<&String>, name: &Letters| {
        label(name, &prefix, suffix.map_or("", String::as_str))
    };
    let mut labels: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(index, name)| of(suffixes.get(index), name))
        .collect();
    // The names must differ without the suffix too.
    let short: Vec<String> = names.iter().map(|name| of(None, name)).collect();
    for group in clashes(&short) {
        for &index in &group {
            let others = group.iter().map(|other| &names[*other]);
            let others: Vec<&Letters> = others.filter(|other| **other != names[index]).collect();
            let suffix = &suffixes[index];
            let name = around_difference(&names[index], &others, room(suffix));
            labels[index] = with_suffix(&name, suffix);
        }
    }
    // The last help is the number in the list.
    for index in clashes(&labels).into_iter().flatten() {
        let (number, suffix) = (format!(" #{}", index + 1), &suffixes[index]);
        let room = room(suffix) - isize::try_from(number.len()).unwrap_or(0);
        let name = around_difference(&names[index], &[], room) + &number;
        labels[index] = with_suffix(&name, suffix);
    }
    labels
}
