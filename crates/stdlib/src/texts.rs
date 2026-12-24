//! Small modules for texts and numbers: `difflib`, `html`, `math`, `mimetypes`, `shlex` and `typing`.

use std::{collections::HashMap, ops::Range};

use ferrmes_base::{mimes, quoting};
use futures_util::future::BoxFuture;

use crate::{arguments::class_name, prelude::*, record::items_of};

/// `difflib.SequenceMatcher(isjunk, a, b)` for two texts. The crate `difflib` keeps the wrong letters of
/// a text with 200 or more: 0.95 instead of 0.05 for the ratio of two long texts.
struct Matcher {
    a: Vec<char>,
    b: Vec<char>,
}

fn matcher(args: &Args) -> Result<Val> {
    if args.given(0, "isjunk").is_some_and(|junk| !junk.is_none()) {
        let text = "the gateway does not know isjunk of SequenceMatcher";
        return Err(Error::new("builtins:NotImplementedError", text));
    }
    let letters = |place, name| {
        args.maybe_text(place, name)
            .unwrap_or_default()
            .chars()
            .collect()
    };
    Ok(Val::object(Matcher {
        a: letters(1, "a"),
        b: letters(2, "b"),
    }))
}

impl Matcher {
    /// The number of letters that both texts have in the same order.
    fn same(&self) -> usize {
        let mut places: HashMap<char, Vec<usize>> = HashMap::new();
        for (place, letter) in self.b.iter().enumerate() {
            places.entry(*letter).or_default().push(place);
        }
        // Python leaves out letters that a long text has often.
        let count = self.b.len();
        if count >= 200 {
            places.retain(|_, places| places.len() <= count / 100 + 1);
        }
        let mut same = 0;
        let mut next = vec![(0..self.a.len(), 0..count)];
        while let Some((in_a, in_b)) = next.pop() {
            let (a, b, size) = self.longest(&places, &in_a, &in_b);
            if size > 0 {
                same += size;
                next.push((in_a.start..a, in_b.start..b));
                next.push((a + size..in_a.end, b + size..in_b.end));
            }
        }
        same
    }

    #[expect(clippy::cast_precision_loss, reason = "Python does it in the same way")]
    fn ratio(&self) -> f64 {
        let all = self.a.len() + self.b.len();
        if all == 0 {
            1.0
        } else {
            2.0 * self.same() as f64 / all as f64
        }
    }

    /// The first of the longest parts that both texts have in these places.
    fn longest(
        &self,
        places: &HashMap<char, Vec<usize>>,
        in_a: &Range<usize>,
        in_b: &Range<usize>,
    ) -> (usize, usize, usize) {
        let mut best = (in_a.start, in_b.start, 0);
        // The length of the same part that ends at a place of `b`.
        let mut before: HashMap<usize, usize> = HashMap::new();
        for a in in_a.clone() {
            let mut now = HashMap::new();
            let known = places.get(&self.a[a]).into_iter().flatten().copied();
            for b in known.filter(|b| in_b.contains(b)) {
                let old = b.checked_sub(1).and_then(|b| before.get(&b));
                let size = old.copied().unwrap_or_default() + 1;
                now.insert(b, size);
                if size > best.2 {
                    best = (a + 1 - size, b + 1 - size, size);
                }
            }
            before = now;
        }
        // The letters that Python left out can make the part longer.
        let (mut a, mut b, mut size) = best;
        while a > in_a.start && b > in_b.start && self.a[a - 1] == self.b[b - 1] {
            (a, b, size) = (a - 1, b - 1, size + 1);
        }
        while a + size < in_a.end && b + size < in_b.end && self.a[a + size] == self.b[b + size] {
            size += 1;
        }
        (a, b, size)
    }
}

/// `difflib.get_close_matches(word, possibilities, n=3, cutoff=0.6)`.
fn close_matches(args: &Args) -> Result<Val> {
    let letters = |value: &Val| text_of(value).unwrap_or_default().chars().collect();
    let word: Vec<char> = letters(args.need(0, "word")?);
    let least = args.float(3, "cutoff")?.unwrap_or(0.6);
    let count = usize::try_from(args.whole(2, "n")?.unwrap_or(3)).unwrap_or_default();
    let possible = items_of(args.need(1, "possibilities")?).unwrap_or_default();
    let mut found: Vec<_> = possible
        .into_iter()
        .map(|value| {
            let (a, b) = (letters(&value), word.clone());
            (Matcher { a, b }.ratio(), value)
        })
        .filter(|(ratio, _)| *ratio >= least)
        .collect();
    // Of two texts that are as close, Python takes the later one of the alphabet first.
    found.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| text_of(&b.1).cmp(&text_of(&a.1)))
    });
    Ok(found
        .into_iter()
        .take(count)
        .map(|(_, value)| value)
        .collect())
}

impl Object for Matcher {
    fn class(&self) -> &'static str {
        "difflib:SequenceMatcher"
    }

    fn has(&self, name: &str) -> bool {
        name == "ratio"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "ratio" {
                return Err(Error::no_field(self.class(), name));
            }
            Ok(self.ratio().into())
        })
    }
}

/// `html.escape(s, quote=True)`.
fn escape(args: &Args) -> Result<String> {
    let text = args.maybe_text(0, "s");
    let text = text.ok_or_else(|| type_error("html.escape needs a text"))?;
    Ok(if args.flag(1, "quote", true) {
        html_escape::encode_quoted_attribute(&text).into_owned()
    } else {
        html_escape::encode_text(&text).into_owned()
    })
}

fn guess_type(args: &Args) -> Result<Val> {
    let name = args.path(0, "url")?;
    let name = name.to_string_lossy();
    let (kind, packed) = mimes::guess(&name, args.flag(1, "strict", true));
    Ok(Val::tuple([kind.into(), packed.into()]))
}

fn endings(args: &Args) -> Result<Vec<&'static str>> {
    let kind = args.text(0, "type")?.to_lowercase();
    Ok(mimes::endings(&kind, args.flag(1, "strict", true)))
}

fn split(args: &Args) -> Result<Val> {
    if args.flag(1, "comments", false) || !args.flag(2, "posix", true) {
        let text = "the gateway knows shlex.split only without comments and with posix";
        return Err(Error::new("builtins:NotImplementedError", text));
    }
    let words = quoting::split(&args.maybe_text(0, "s").ok_or_else(|| {
        let class = args.items.first().map_or("nothing", class_name);
        value_error(format!("s argument must not be {class}"))
    })?);
    let words = words.map_err(|error| value_error(error.to_string()))?;
    Ok(words.into_iter().map(Val::from).collect())
}

fn quote(args: &Args) -> Result<String> {
    Ok(quoting::quote(args.text(0, "s")?))
}

async fn join(args: Args, world: &World) -> Result<String> {
    let words = world.items(args.need(0, "split_command")?).await?;
    let words = words.iter().map(|given| {
        let text = given.text().ok_or_else(|| type_error("expected string"))?;
        Ok(quoting::quote(text))
    });
    Ok(words.collect::<Result<Vec<_>>>()?.join(" "))
}

fn number(args: &Args) -> Result<f64> {
    args.need_float(0, "x")
}

/// `math.ceil` and the like: a whole number.
fn whole(args: &Args, round: fn(f64) -> f64) -> Result<Val> {
    if let Some(number) = args.items.first().and_then(int_of) {
        return Ok(number.into());
    }
    let number = number(args)?;
    if number.is_nan() {
        return Err(value_error("cannot convert float NaN to integer"));
    }
    if number.is_infinite() {
        let text = "cannot convert float infinity to integer";
        return Err(Error::new("builtins:OverflowError", text));
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the store has no larger numbers"
    )]
    Ok((round(number) as i128).into())
}

/// A function that has no answer for some numbers.
fn real(args: &Args, work: fn(f64) -> f64) -> Result<f64> {
    let number = number(args)?;
    let result = work(number);
    if result.is_nan() && !number.is_nan() || result.is_infinite() && number.is_finite() {
        let shown = Val::from(number).repr();
        return Err(value_error(format!(
            "expected a nonnegative input, got {shown}"
        )));
    }
    Ok(result)
}

pub(crate) static NAMES: Names = &[
    ("difflib:SequenceMatcher", class!(&[], quickly!(matcher))),
    ("difflib:get_close_matches", quick!(close_matches)),
    ("html:escape", quick!(escape)),
    ("mimetypes:guess_type", quick!(guess_type)),
    (
        "mimetypes:guess_extension",
        quick!(|args: &Args| Ok::<_, Error>(endings(args)?.first().copied())),
    ),
    (
        "mimetypes:guess_all_extensions",
        quick!(|args: &Args| Ok::<_, Error>(
            endings(args)?.into_iter().map(Val::from).collect::<Val>()
        )),
    ),
    ("shlex:split", quick!(split)),
    ("shlex:quote", quick!(quote)),
    ("shlex:join", calls!(join)),
    (
        "typing:cast",
        quick!(|args: &Args| Ok::<_, Error>(args.given(1, "val").cloned())),
    ),
    ("math:pi", value!(std::f64::consts::PI)),
    ("math:inf", value!(f64::INFINITY)),
    ("math:nan", value!(f64::NAN)),
    ("math:ceil", quick!(|args: &Args| whole(args, f64::ceil))),
    ("math:floor", quick!(|args: &Args| whole(args, f64::floor))),
    ("math:trunc", quick!(|args: &Args| whole(args, f64::trunc))),
    ("math:sqrt", quick!(|args: &Args| real(args, f64::sqrt))),
    (
        "math:isfinite",
        quick!(|args: &Args| number(args).map(f64::is_finite)),
    ),
    (
        "math:isinf",
        quick!(|args: &Args| number(args).map(f64::is_infinite)),
    ),
    (
        "math:isnan",
        quick!(|args: &Args| number(args).map(f64::is_nan)),
    ),
];
