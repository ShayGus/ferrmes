//! A cron expression, read as `croniter` reads it. The times come from `croner`.
//!
//! `croner` refuses `5/15`, `fri-mon` and `22-2`, which are in jobs of Hermes, and it has other texts of errors.
//! So this file reads the expression and gives the values to `croner`.

use std::{collections::BTreeMap, fmt};

use chrono::{DateTime, NaiveDateTime, TimeDelta, Timelike, Utc};
use croner::{
    Cron,
    parser::{CronParser, Seconds, Year},
};
use ferrmes_base::python;

use super::when::When;

const DAY: usize = 2;
const MONTH: usize = 3;
const WEEKDAY: usize = 4;

/// The lowest and the highest value of each field: minute, hour, day, month, weekday, second, year.
const RANGES: [(u32, u32); 7] = [
    (0, 59),
    (0, 23),
    (1, 31),
    (1, 12),
    (0, 6),
    (0, 59),
    (1970, 2099),
];
const MEANS_ALL: [usize; 7] = [60, 24, 31, 12, 7, 60, 130];
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// An error of `croniter`: the class and the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadCron {
    pub class: &'static str,
    pub text: String,
}

impl BadCron {
    fn cron(text: impl Into<String>) -> Self {
        Self {
            class: "CroniterBadCronError",
            text: text.into(),
        }
    }
}

impl fmt::Display for BadCron {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.text)
    }
}

/// A value of a field, after the reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Entry {
    Number(u32),
    /// `l`: the last day of the month.
    Last,
    All,
}

/// Which one of the weekdays of a month: `5#2` or `l5`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Nth {
    Number(u32),
    Last,
}

/// `croniter(expression)`.
#[derive(Clone, Debug)]
pub struct Crontab {
    /// The parts of the union of day and weekday: the time is the first one of them. A part has more than one
    /// expression when `croner` needs one for the short months.
    parts: Vec<Vec<Cron>>,
    any_hour: bool,
}

/// A piece of a list in a field that is still to read.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Piece {
    text: String,
    nth: Option<Nth>,
}

struct Reader<'a> {
    /// The expression as the person wrote it, for the errors.
    written: &'a str,
    fields: Vec<String>,
    nth: BTreeMap<Entry, Vec<Nth>>,
    nearest_weekday: Option<u32>,
}

impl Crontab {
    pub fn read(written: &str) -> Result<Self, BadCron> {
        let lower = written.to_lowercase();
        let known = match lower.as_str() {
            "@midnight" | "@daily" => "0 0 * * *",
            "@hourly" => "0 * * * *",
            "@weekly" => "0 0 * * 0",
            "@monthly" => "0 0 1 * *",
            "@yearly" | "@annually" => "0 0 1 1 *",
            other => other,
        };
        let fields: Vec<String> = python::words(known).map(str::to_owned).collect();
        if !(5..=7).contains(&fields.len()) {
            return Err(BadCron::cron(
                "Exactly 5, 6 or 7 columns has to be specified for iterator expression.",
            ));
        }
        let mut reader = Reader {
            written,
            fields,
            nth: BTreeMap::new(),
            nearest_weekday: None,
        };
        let mut values = Vec::new();
        for index in 0..reader.fields.len() {
            values.push(reader.field(index)?);
        }
        reader.check_weekdays(&values[WEEKDAY])?;
        reader.finish(&values)
    }

    /// The first time after `from`, on a clock without a zone.
    pub fn next_on_clock(&self, from: NaiveDateTime) -> Option<NaiveDateTime> {
        self.on_clock(from, false)
    }

    /// The last time before `from`, on a clock without a zone.
    pub fn previous_on_clock(&self, from: NaiveDateTime) -> Option<NaiveDateTime> {
        self.on_clock(from, true)
    }

    /// `croniter(expression, now).get_next(datetime)`.
    pub fn next(&self, now: &When) -> Option<When> {
        self.step(now, false)
    }

    /// `croniter(expression, now).get_prev(datetime)`.
    pub fn previous(&self, now: &When) -> Option<When> {
        self.step(now, true)
    }

    fn on_clock(&self, from: NaiveDateTime, is_back: bool) -> Option<NaiveDateTime> {
        // `croner` counts whole seconds. A time before 10:00:00.5 can be 10:00:00.
        let whole = from.with_nanosecond(0)?;
        let from = if is_back && whole != from {
            whole + TimeDelta::seconds(1)
        } else {
            whole
        };
        let from: DateTime<Utc> = from.and_utc();
        let times = self.parts.iter().map(|part| {
            if is_back {
                part.iter()
                    .filter_map(|cron| cron.find_previous_occurrence(&from, false).ok())
                    .max()
            } else {
                part.iter()
                    .filter_map(|cron| cron.find_next_occurrence(&from, false).ok())
                    .min()
            }
        });
        // One part without a time is an error in `croniter`, also when the other part has one.
        let times = times.collect::<Option<Vec<_>>>()?.into_iter();
        let time = if is_back { times.max() } else { times.min() };
        time.map(|time| time.naive_utc())
    }

    /// The next time in a zone, where the clock can jump.
    fn step(&self, now: &When, is_back: bool) -> Option<When> {
        let follows = |time: &When, before: &When| {
            if is_back {
                time < before
            } else {
                time > before
            }
        };
        let mut clock = self.on_clock(now.clock(), is_back)?;
        let (mut time, mut exists) = in_zone(clock, now, is_back);
        if !exists && (!follows(&time, now) || self.any_hour) {
            while !exists {
                clock = self.on_clock(clock, is_back)?;
                (time, exists) = in_zone(clock, now, is_back);
            }
        }
        let jump = time.offset() - now.offset();
        if jump == TimeDelta::zero() {
            return Some(time);
        }
        // The clock jumped. There can be an earlier time with the other distance from UTC.
        let other = self.on_clock(now.clock() + jump, is_back)?;
        let (other, _) = in_zone(other, now, is_back);
        Some(if follows(&other, now) && follows(&time, &other) {
            other
        } else {
            time
        })
    }
}

/// Puts a clock into the zone of `now`. The second value says whether the zone has this time.
fn in_zone(clock: NaiveDateTime, now: &When, is_back: bool) -> (When, bool) {
    let zone = now.zone();
    let exists = |time: &When| time.in_zone(zone).clock() == time.clock();
    let mut time = When::on_clock(clock, zone, is_back);
    if !exists(&time) {
        let mut clock = clock;
        while !exists(&time) {
            clock += TimeDelta::minutes(1);
            time = When::on_clock(clock, zone, is_back);
        }
        return (time, false);
    }
    let farther = When::on_clock(clock, zone, !is_back);
    let follows = if is_back { time < *now } else { time > *now };
    if time.offset() != farther.offset() && !follows {
        time = farther;
    }
    (time, true)
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

impl Reader<'_> {
    fn bad(&self, rest: &str) -> BadCron {
        BadCron::cron(format!("[{}] is not acceptable{rest}", self.written))
    }

    fn not_a_name(&self) -> BadCron {
        BadCron {
            class: "CroniterNotAlphaError",
            text: format!("[{}] is not acceptable", self.fields.join(" ")),
        }
    }

    /// The number of a name such as `mon`.
    fn number_of(&self, index: usize, name: &str) -> Result<String, BadCron> {
        let place = |names: &[&str]| names.iter().position(|known| *known == name);
        match index {
            DAY if name == "l" => Some("l".to_owned()),
            MONTH => place(&MONTHS).map(|place| (place + 1).to_string()),
            WEEKDAY => place(&WEEKDAYS).map(|place| place.to_string()),
            _ => None,
        }
        .ok_or_else(|| self.not_a_name())
    }

    /// `0` is the first day or month in the longer forms, and `7` is Sunday.
    fn known_as(&self, value: u32, index: usize) -> u32 {
        let known = match (index, value) {
            (DAY | MONTH, 0) => 1,
            (WEEKDAY, 7) => 0,
            _ => return value,
        };
        let stays = match self.fields.len() {
            5 => index == DAY || index == MONTH,
            6 => index == MONTH || index == WEEKDAY,
            _ => true,
        };
        if stays { value } else { known }
    }

    fn field(&mut self, index: usize) -> Result<Vec<Entry>, BadCron> {
        let written = random_value(&self.fields[index].clone(), index)?;
        let written = if written.contains('?') {
            if written != "?" {
                return Err(self.bad(". Question mark can not used with other characters"));
            }
            if index != DAY && index != WEEKDAY {
                return Err(
                    self.bad(". Question mark can only used in day_of_month or day_of_week")
                );
            }
            "*".to_owned()
        } else {
            written
        };
        let mut pieces: Vec<Piece> = written
            .split(',')
            .map(|text| Piece {
                text: text.to_owned(),
                nth: None,
            })
            .collect();
        let mut values: Vec<Entry> = Vec::new();
        let mut seen: Vec<Piece> = Vec::new();
        while let Some(piece) = pieces.pop() {
            let mut piece = piece;
            if index == WEEKDAY && piece.nth.is_none() {
                piece = self.weekday(piece)?;
            }
            if index == DAY
                && let Some(day) =
                    self.nearest(&piece.text, pieces.is_empty() && values.is_empty())?
            {
                self.nearest_weekday = Some(day);
                values.push(Entry::Number(day));
                continue;
            }
            if let Some((low, high, step)) = range_of(&piece.text, index) {
                let numbers = self.range(index, &low, &high, step.as_deref())?;
                let nth = piece.nth.filter(|nth| *nth != Nth::Last);
                let new: Vec<Piece> = numbers
                    .into_iter()
                    .map(|number| Piece {
                        text: number.to_string(),
                        nth,
                    })
                    .collect();
                pieces.extend(new.iter().filter(|piece| !seen.contains(piece)).cloned());
                seen.extend(new);
                continue;
            }
            let value = self.single(index, &piece.text)?;
            values.push(value);
            if index == WEEKDAY
                && let Some(nth) = piece.nth
            {
                self.nth.entry(value).or_default().push(nth);
            }
        }
        values.sort_unstable();
        values.dedup();
        let is_star = |index: usize| self.fields[index].contains('*');
        let is_all = values.len() == MEANS_ALL[index]
            && !(index == DAY && !is_star(WEEKDAY) || index == WEEKDAY && !is_star(DAY));
        Ok(if is_all { vec![Entry::All] } else { values })
    }

    /// `2#3` and `l3`.
    fn weekday(&self, piece: Piece) -> Result<Piece, BadCron> {
        if let Some(day) = piece.text.strip_prefix('l').filter(|day| is_number(day)) {
            return Ok(Piece {
                text: day.to_owned(),
                nth: Some(Nth::Last),
            });
        }
        let Some((days, nth)) = piece
            .text
            .split_once('#')
            .filter(|(days, nth)| is_number(nth) && is_day_name(days))
        else {
            return Ok(piece);
        };
        let number = nth.parse().unwrap_or(u32::MAX);
        if !(1..=5).contains(&number) {
            let shown = nth.trim_start_matches('0');
            let shown = if shown.is_empty() { "0" } else { shown };
            return Err(self.bad(&format!(". Invalid day_of_week value: '{shown}'")));
        }
        Ok(Piece {
            text: days.to_owned(),
            nth: Some(Nth::Number(number)),
        })
    }

    /// `15w` and `w15`: the weekday that is nearest to a day.
    fn nearest(&self, text: &str, is_alone: bool) -> Result<Option<u32>, BadCron> {
        let day = text.strip_suffix('w').or_else(|| text.strip_prefix('w'));
        let Some(day) = day.filter(|day| is_number(day)) else {
            return Ok(None);
        };
        let number = day.parse().unwrap_or(u32::MAX);
        if !(1..=31).contains(&number) {
            return Err(self.bad(&format!(
                ", nearest weekday day value '{number}' out of range"
            )));
        }
        if !is_alone {
            return Err(
                self.bad(". 'W' can only be used with a single day value, not in a list or range")
            );
        }
        Ok(Some(number))
    }

    /// The numbers of `low-high/step`.
    fn range(
        &self,
        index: usize,
        low: &str,
        high: &str,
        step: Option<&str>,
    ) -> Result<Vec<u32>, BadCron> {
        let written = self.written;
        let high = if index == DAY && high == "l" {
            "31"
        } else {
            high
        };
        let read = |text: &str| {
            if is_number(text) {
                Ok(text.to_owned())
            } else {
                self.number_of(index, text)
            }
        };
        let (low, high) = (read(low)?, read(high)?);
        let step: usize = step.map_or(1, |step| step.parse().unwrap_or(usize::MAX));
        if step == 0 {
            return Err(BadCron::cron(format!(
                "[{written}] step '0' in field {index} is not acceptable"
            )));
        }
        if !is_number(&low) || !is_number(&high) {
            return Err(BadCron::cron(format!(
                "[{written}] bands '{low}-{high}' in field {index} are not acceptable"
            )));
        }
        let read = |text: &str| self.known_as(text.parse().unwrap_or(u32::MAX), index);
        let (low, high) = (read(&low), read(&high));
        let (first, last) = RANGES[index];
        if low.max(high) > last {
            return Err(BadCron::cron(format!("{written} is out of bands")));
        }
        if low < high {
            return Ok((low..=high).step_by(step).collect());
        }
        if low == high {
            return Ok((first..=last).step_by(step).collect());
        }
        // The range goes over the end: `fri-mon`.
        let mut numbers: Vec<u32> = (low..=last).step_by(step).collect();
        let to_skip = numbers.last().map_or(0, |end| {
            let count = (last - first + 1) as usize;
            let (place, skipped) = ((end - first) as usize, (last - end) as usize);
            if place.saturating_add(step) > count && skipped < step {
                step - skipped
            } else {
                0
            }
        });
        // `croniter` counts from the first value itself, not from the one before.
        let start = u32::try_from(to_skip)
            .unwrap_or(u32::MAX)
            .saturating_add(first);
        numbers.extend((start..=high).step_by(step));
        Ok(numbers)
    }

    fn single(&self, index: usize, text: &str) -> Result<Entry, BadCron> {
        if text.starts_with('-') {
            return Err(self.bad(", negative numbers not allowed"));
        }
        if text == "*" {
            return Ok(Entry::All);
        }
        let text = if is_number(text) {
            text.to_owned()
        } else {
            self.number_of(index, text)?
        };
        if text == "l" {
            return Ok(Entry::Last);
        }
        let number = self.known_as(text.parse().unwrap_or(u32::MAX), index);
        let (first, last) = RANGES[index];
        if (first..=last).contains(&number) {
            Ok(Entry::Number(number))
        } else {
            Err(self.bad(", out of range"))
        }
    }

    /// Plain weekdays and `5#2` do not go together.
    fn check_weekdays(&self, weekdays: &[Entry]) -> Result<(), BadCron> {
        if self.nth.is_empty() || weekdays.len() == MEANS_ALL[WEEKDAY] {
            return Ok(());
        }
        let plain: Vec<String> = weekdays
            .iter()
            .filter(|day| **day != Entry::All && !self.nth.contains_key(day))
            .map(|day| entry_text(*day))
            .collect();
        if plain.is_empty() {
            return Ok(());
        }
        let nth: Vec<String> = self
            .nth
            .iter()
            .map(|(day, nth)| {
                let day = match day {
                    Entry::All => "'*'".to_owned(),
                    day => entry_text(*day),
                };
                let nth: Vec<String> = nth
                    .iter()
                    .map(|nth| match nth {
                        Nth::Number(number) => number.to_string(),
                        Nth::Last => "'l'".to_owned(),
                    })
                    .collect();
                format!("{day}: {{{}}}", nth.join(", "))
            })
            .collect();
        Err(BadCron {
            class: "CroniterUnsupportedSyntaxError",
            text: format!(
                "day-of-week field does not support mixing literal values and nth day of week \
                 syntax.  Cron: '{}'    dow={{{}}} vs nth={{{}}}",
                self.written,
                plain.join(", "),
                nth.join(", ")
            ),
        })
    }

    /// Gives the values to `croner`.
    fn finish(&self, values: &[Vec<Entry>]) -> Result<Crontab, BadCron> {
        // `croniter` looks at `15w` and `5#2` instead of the list, also where the list is open.
        let is_nearest = self.nearest_weekday.is_some();
        let nth = (!self.nth.is_empty()).then(|| self.nth_text());
        let weekday = |values: &[Entry]| nth.clone().unwrap_or_else(|| list_text(values));
        let second = values
            .get(5)
            .map_or_else(|| "0".to_owned(), |values| list_text(values));
        let year = values
            .get(6)
            .map_or_else(|| "*".to_owned(), |values| list_text(values));
        let (minute, hour) = (list_text(&values[0]), list_text(&values[1]));
        let is_all = |index: usize| values[index].contains(&Entry::All);
        // With a day and a weekday, a time fits when one of them fits.
        let days = if is_all(DAY) || is_all(WEEKDAY) {
            vec![(list_text(&values[DAY]), weekday(&values[WEEKDAY]))]
        } else {
            vec![
                (list_text(&values[DAY]), weekday(&[Entry::All])),
                ("*".to_owned(), weekday(&values[WEEKDAY])),
            ]
        };
        let parser = CronParser::builder()
            .seconds(Seconds::Required)
            .year(Year::Required)
            .dom_and_dow(true)
            .build();
        let read = |day: &str, month: &str, weekday: &str| {
            let text = format!("{second} {minute} {hour} {day} {month} {weekday} {year}");
            let cron = parser.parse(&text);
            cron.map_err(|error| BadCron::cron(error.to_string()))
        };
        let parts = days.into_iter().map(|(day, weekday)| {
            let months = if is_nearest {
                self.nearest_days(&values[MONTH])
            } else {
                vec![(day, list_text(&values[MONTH]))]
            };
            let months = months.iter();
            months
                .map(|(day, month)| read(day, month, &weekday))
                .collect()
        });
        let parts = parts.collect::<Result<_, _>>()?;
        Ok(Crontab {
            parts,
            any_hour: is_all(1),
        })
    }

    /// The days of `15w`, with their months. In a month without a day 31, `31w` is the last weekday of it, and `croner`
    /// leaves such a month out.
    fn nearest_days(&self, months: &[Entry]) -> Vec<(String, String)> {
        let day = self.nearest_weekday.unwrap_or(1);
        let has_day = |month: u32| {
            day <= match month {
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            }
        };
        let is_open =
            |month: u32| months.contains(&Entry::All) || months.contains(&Entry::Number(month));
        let (long, short): (Vec<u32>, Vec<u32>) = (1..=12)
            .filter(|month| is_open(*month))
            .partition(|month| has_day(*month));
        let list = |months: Vec<u32>| {
            let months: Vec<String> = months.iter().map(u32::to_string).collect();
            months.join(",")
        };
        [
            (format!("{day}W"), list(long)),
            ("LW".to_owned(), list(short)),
        ]
        .into_iter()
        .filter(|(_, months)| !months.is_empty())
        .collect()
    }

    fn nth_text(&self) -> String {
        let all: Vec<Entry> = (0..7).map(Entry::Number).collect();
        let parts: Vec<String> = self
            .nth
            .iter()
            .flat_map(|(day, nth)| {
                let days = match day {
                    Entry::All => all.clone(),
                    day => vec![*day],
                };
                days.into_iter().flat_map(|day| {
                    nth.iter().map(move |nth| match nth {
                        Nth::Number(number) => format!("{}#{number}", entry_text(day)),
                        Nth::Last => format!("{}#L", entry_text(day)),
                    })
                })
            })
            .collect();
        parts.join(",")
    }
}

fn entry_text(entry: Entry) -> String {
    match entry {
        Entry::Number(number) => number.to_string(),
        Entry::Last => "L".to_owned(),
        Entry::All => "*".to_owned(),
    }
}

fn list_text(values: &[Entry]) -> String {
    if values.contains(&Entry::All) {
        return "*".to_owned();
    }
    let values: Vec<String> = values.iter().map(|value| entry_text(*value)).collect();
    values.join(",")
}

/// What `croniter` takes before `#`: a day, two days, a month, or a word.
fn is_day_name(text: &str) -> bool {
    let is_range_of = |names: &[&str]| {
        text.split_once('-')
            .is_some_and(|(low, high)| names.contains(&low) && names.contains(&high))
    };
    let is_word = !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '_');
    is_word || is_range_of(&WEEKDAYS) || is_range_of(&MONTHS)
}

/// The parts of `low-high/step`, `*/step` and `low/step`.
fn range_of(text: &str, index: usize) -> Option<(String, String, Option<String>)> {
    let (first, last) = RANGES[index];
    let with_star = text
        .strip_prefix("*/")
        .filter(|step| !step.is_empty())
        .map(|step| format!("{first}-{last}/{step}"));
    split_range(with_star.as_deref().unwrap_or(text)).or_else(|| {
        let (low, step) = text.rsplit_once('/')?;
        (!low.is_empty() && !step.is_empty())
            .then(|| split_range(&format!("{low}-{last}/{step}")))
            .flatten()
    })
}

/// `^([^-]+)-([^-/]+)(/(\d+))?$`
fn split_range(text: &str) -> Option<(String, String, Option<String>)> {
    let (low, rest) = text.split_once('-')?;
    let (high, step) = match rest.split_once('/') {
        Some((high, step)) => (high, Some(step)),
        None => (rest, None),
    };
    let is_good =
        !low.is_empty() && !high.is_empty() && !high.contains('-') && step.is_none_or(is_number);
    is_good.then(|| (low.to_owned(), high.to_owned(), step.map(str::to_owned)))
}

/// `r`, `r(1-5)` and `r/5`: a random value. `h` needs a name that Hermes does not give.
fn random_value(text: &str, index: usize) -> Result<String, BadCron> {
    let kept = || Ok(text.to_owned());
    let Some(kind) = text.chars().next().filter(|kind| matches!(kind, 'h' | 'r')) else {
        return kept();
    };
    let rest = &text[1..];
    let (range, rest) = match rest.strip_prefix('(').and_then(|rest| rest.split_once(')')) {
        Some((range, rest)) => {
            let range = range
                .split_once('-')
                .filter(|(begin, end)| is_number(begin) && is_number(end));
            let Some((begin, end)) = range else {
                return kept();
            };
            let read = |text: &str| text.parse::<u32>().unwrap_or(u32::MAX);
            (Some((read(begin), read(end))), rest)
        }
        None => (None, rest),
    };
    let divisor = match rest.strip_prefix('/') {
        Some(divisor) if is_number(divisor) => Some(divisor.parse::<u32>().unwrap_or(u32::MAX)),
        None if rest.is_empty() => None,
        _ => return kept(),
    };
    if kind == 'h' {
        return Err(BadCron::cron("Hashed definitions must include hash_id"));
    }
    if range.is_some_and(|(begin, end)| begin >= end) {
        return Err(BadCron::cron("Range end must be greater than range begin"));
    }
    if divisor == Some(0) {
        return Err(BadCron::cron(format!("Bad expression: {text}")));
    }
    let (first, last) = range.unwrap_or(RANGES[index]);
    Ok(match divisor {
        Some(divisor) => {
            let start = fastrand::u32(0..divisor).saturating_add(first);
            format!("{start}-{last}/{divisor}")
        }
        None => fastrand::u32(first..=last).to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each line has an expression, the next times and the last times of `croniter`, or its error.
    #[test]
    fn gives_the_times_of_croniter() {
        let now = NaiveDateTime::parse_from_str("2026-12-24T10:41:00", "%Y-%m-%dT%H:%M:%S");
        let now = now.unwrap_or_default();
        let mut wrong = Vec::new();
        for line in include_str!("crontab.tsv").lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            let [written, next, previous] = parts[..] else {
                continue;
            };
            let several = |cron: &Crontab, is_back: bool, count: usize| {
                let mut texts = Vec::new();
                let mut time = now;
                for _ in 0..count {
                    match cron.on_clock(time, is_back) {
                        Some(found) => time = found,
                        None => return "ERR CroniterBadDateError".to_owned(),
                    }
                    texts.push(time.format("%Y-%m-%dT%H:%M:%S").to_string());
                }
                texts.join(" ")
            };
            let got = match Crontab::read(written) {
                Ok(cron) => [several(&cron, false, 5), several(&cron, true, 3)],
                Err(error) => {
                    let text = format!("ERR {}: {}", error.class, error.text);
                    [text.clone(), text]
                }
            };
            if got != [next, previous] {
                wrong.push(format!("{line}\n  got {}\t{}", got[0], got[1]));
            }
        }
        assert!(
            wrong.is_empty(),
            "{} wrong\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    }
}
