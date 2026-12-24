//! `itertools`: iterators over other iterators. A step of the first one takes only as many steps of the others as it
//! needs.

use futures_util::future::BoxFuture;
use itertools::Itertools as _;

use crate::{
    iterate::{Any, Source, iterator},
    operator,
    prelude::*,
};

type Next<'a> = BoxFuture<'a, Result<Option<Val>>>;

/// `chain(*iterables)` and `chain.from_iterable(iterables)`.
struct Chain {
    all: Any,
    own: Option<Any>,
}

impl Source for Chain {
    fn next<'a>(&'a mut self, world: &'a World) -> Next<'a> {
        Box::pin(async {
            loop {
                if let Some(own) = &mut self.own
                    && let Some(next) = own.next(world).await?
                {
                    return Ok(Some(next));
                }
                match self.all.next(world).await? {
                    Some(next) => self.own = Some(Any::of(&next, world).await?),
                    None => return Ok(None),
                }
            }
        })
    }
}

async fn chain(args: Args, world: &World) -> Result {
    let all = Any::of(&Val::tuple(args.items), world).await?;
    Ok(iterator("itertools:chain", Chain { all, own: None }))
}

async fn chain_all(args: Args, world: &World) -> Result {
    let all = Any::of(args.need(0, "iterable")?, world).await?;
    Ok(iterator("itertools:chain", Chain { all, own: None }))
}

struct Repeat {
    value: Val,
    left: Option<i64>,
}

impl Source for Repeat {
    fn next<'a>(&'a mut self, _: &'a World) -> Next<'a> {
        let is_done = self.left.is_some_and(|left| left <= 0);
        self.left = self.left.map(|left| left - 1);
        let next = (!is_done).then(|| self.value.clone());
        Box::pin(async { Ok(next) })
    }
}

struct Count {
    next: Val,
    step: Val,
}

impl Source for Count {
    fn next<'a>(&'a mut self, world: &'a World) -> Next<'a> {
        Box::pin(async {
            let add = world.name("operator:add")?;
            let given = Args::new([self.next.clone(), self.step.clone()]);
            let next = world.run(&add, given).await?;
            Ok(Some(std::mem::replace(&mut self.next, next)))
        })
    }
}

struct Part {
    all: Any,
    /// How many things to leave out before the next one.
    skip: usize,
    step: usize,
    left: Option<usize>,
}

impl Source for Part {
    fn next<'a>(&'a mut self, world: &'a World) -> Next<'a> {
        Box::pin(async {
            if self.left == Some(0) {
                return Ok(None);
            }
            for _ in 0..self.skip {
                if self.all.next(world).await?.is_none() {
                    self.left = Some(0);
                    return Ok(None);
                }
            }
            self.skip = self.step - 1;
            self.left = self.left.map(|left| left - 1);
            self.all.next(world).await
        })
    }
}

async fn islice(args: Args, world: &World) -> Result {
    let number = |place: usize, text: &str| match args.items.get(place) {
        None | Some(Val::None) => Ok(None),
        Some(value) => {
            let number = int_of(value).and_then(|number| usize::try_from(number).ok());
            number.map(Some).ok_or_else(|| value_error(text))
        }
    };
    let (first, end, step) = if args.items.len() < 3 {
        let text = "Stop argument for islice() must be None or an integer: 0 <= x <= sys.maxsize.";
        (0, number(1, text)?, 1)
    } else {
        let text = "Indices for islice() must be None or an integer: 0 <= x <= sys.maxsize.";
        let step = number(3, "Step for islice() must be a positive integer or None.")?.unwrap_or(1);
        (number(1, text)?.unwrap_or_default(), number(2, text)?, step)
    };
    if step == 0 {
        return Err(value_error(
            "Step for islice() must be a positive integer or None.",
        ));
    }
    Ok(iterator(
        "itertools:islice",
        Part {
            all: Any::of(args.need(0, "iterable")?, world).await?,
            skip: first,
            step,
            left: end.map(|end| end.saturating_sub(first).div_ceil(step)),
        },
    ))
}

struct Compress {
    data: Any,
    selectors: Any,
}

impl Source for Compress {
    fn next<'a>(&'a mut self, world: &'a World) -> Next<'a> {
        Box::pin(async {
            while let Some(next) = self.data.next(world).await? {
                match self.selectors.next(world).await? {
                    None => return Ok(None),
                    Some(is_wanted) if is_wanted.is_true() => return Ok(Some(next)),
                    Some(_) => {}
                }
            }
            Ok(None)
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// `filterfalse`.
    Leave,
    /// `takewhile`.
    Until,
    /// `dropwhile`.
    After,
    /// `starmap`: the things are the arguments.
    Star,
}

struct Tested {
    way: Way,
    function: Option<Val>,
    all: Any,
    is_over: bool,
}

impl Tested {
    async fn of(way: Way, args: &Args, world: &World) -> Result<Self> {
        Ok(Self {
            way,
            function: args.get(0, "function").cloned(),
            all: Any::of(args.need(1, "iterable")?, world).await?,
            is_over: false,
        })
    }

    async fn ask(&self, args: Args, world: &World) -> Result {
        match &self.function {
            Some(function) => world.call(function, "__call__", args).await,
            None => Ok(args.items.into_iter().next().unwrap_or_default()),
        }
    }
}

impl Source for Tested {
    fn next<'a>(&'a mut self, world: &'a World) -> Next<'a> {
        Box::pin(async {
            if self.way == Way::Until && self.is_over {
                return Ok(None);
            }
            while let Some(next) = self.all.next(world).await? {
                if self.way == Way::Star {
                    let args = Args::new(world.items(&next).await?);
                    return self.ask(args, world).await.map(Some);
                }
                if self.way == Way::After && self.is_over {
                    return Ok(Some(next));
                }
                let answer = self.ask(Args::new([next.clone()]), world).await?.is_true();
                match (self.way, answer) {
                    (Way::Until, true) | (Way::Leave, false) => return Ok(Some(next)),
                    (Way::Until, false) => {
                        self.is_over = true;
                        return Ok(None);
                    }
                    (Way::After, false) => {
                        self.is_over = true;
                        return Ok(Some(next));
                    }
                    _ => {}
                }
            }
            Ok(None)
        })
    }
}

async fn combinations(args: Args, world: &World) -> Result {
    let items = world.items(args.need(0, "iterable")?).await?;
    let size = usize::try_from(args.need_whole(1, "r")?);
    let size = size.map_err(|_| value_error("r must be non-negative"))?;
    let all: Val = items
        .into_iter()
        .combinations(size)
        .map(Val::tuple)
        .collect();
    Ok(iterator(
        "itertools:combinations",
        Any::of(&all, world).await?,
    ))
}

async fn product(args: Args, world: &World) -> Result {
    let mut parts = Vec::new();
    for part in &args.items {
        parts.push(world.items(part).await?);
    }
    let times = usize::try_from(args.whole(usize::MAX, "repeat")?.unwrap_or(1)).unwrap_or_default();
    let parts = std::iter::repeat_n(parts, times).flatten();
    let all: Val = parts.multi_cartesian_product().map(Val::tuple).collect();
    Ok(iterator("itertools:product", Any::of(&all, world).await?))
}

/// `zip_longest` and `pairwise` know all their things at once.
async fn zip_longest(args: Args, world: &World) -> Result {
    let fill = args.named("fillvalue").cloned().unwrap_or_default();
    let mut all = Vec::new();
    for part in &args.items {
        all.push(world.items(part).await?);
    }
    let count = all.iter().map(Vec::len).max().unwrap_or_default();
    let row = |place: usize| {
        Val::tuple(
            all.iter()
                .map(|part| part.get(place).unwrap_or(&fill).clone()),
        )
    };
    let rows: Val = (0..count).map(row).collect();
    Ok(iterator(
        "itertools:zip_longest",
        Any::of(&rows, world).await?,
    ))
}

async fn pairwise(args: Args, world: &World) -> Result {
    let items = world.items(args.need(0, "iterable")?).await?;
    let pairs: Val = items
        .windows(2)
        .map(|pair| Val::tuple(pair.to_vec()))
        .collect();
    Ok(iterator(
        "itertools:pairwise",
        Any::of(&pairs, world).await?,
    ))
}

struct Batched {
    all: Any,
    size: usize,
}

impl Source for Batched {
    fn next<'a>(&'a mut self, world: &'a World) -> Next<'a> {
        Box::pin(async {
            let mut batch = Vec::new();
            while batch.len() < self.size
                && let Some(next) = self.all.next(world).await?
            {
                batch.push(next);
            }
            Ok((!batch.is_empty()).then(|| Val::tuple(batch)))
        })
    }
}

struct Accumulate {
    all: Any,
    function: Option<Val>,
    total: Option<Val>,
    begins_with_total: bool,
}

impl Source for Accumulate {
    fn next<'a>(&'a mut self, world: &'a World) -> Next<'a> {
        Box::pin(async {
            if std::mem::take(&mut self.begins_with_total) {
                return Ok(self.total.clone());
            }
            let Some(next) = self.all.next(world).await? else {
                return Ok(None);
            };
            let total = match (self.total.take(), &self.function) {
                (None, _) => next,
                (Some(total), Some(function)) => {
                    world
                        .call(function, "__call__", Args::new([total, next]))
                        .await?
                }
                (Some(total), None) => {
                    operator::operate(operator::ADD, &total, &next, world).await?
                }
            };
            self.total = Some(total.clone());
            Ok(Some(total))
        })
    }
}

/// `groupby(iterable, key)`: pairs of a key and an iterator. The things of a group are read with the group.
struct Groups {
    all: Any,
    key: Option<Val>,
    next: Option<(Val, Val)>,
}

impl Groups {
    async fn read(&mut self, world: &World) -> Result<Option<(Val, Val)>> {
        let Some(next) = self.all.next(world).await? else {
            return Ok(None);
        };
        let key = match &self.key {
            Some(key) => {
                world
                    .call(key, "__call__", Args::new([next.clone()]))
                    .await?
            }
            None => next.clone(),
        };
        Ok(Some((key, next)))
    }
}

impl Source for Groups {
    fn next<'a>(&'a mut self, world: &'a World) -> Next<'a> {
        Box::pin(async {
            let first = match self.next.take() {
                Some(first) => Some(first),
                None => self.read(world).await?,
            };
            let Some((key, first)) = first else {
                return Ok(None);
            };
            let mut group = vec![first];
            while let Some((other, next)) = self.read(world).await? {
                if !other.is_equal(&key) {
                    self.next = Some((other, next));
                    break;
                }
                group.push(next);
            }
            Ok(Some(Val::tuple([key, crate::iterate::over(group)])))
        })
    }
}

macro_rules! tested {
    ($name:literal, $way:expr) => {
        class!(
            &[],
            calling!(async |args: Args, world: &World| {
                Ok::<_, Error>(iterator($name, Tested::of($way, &args, world).await?))
            })
        )
    };
}

/// `heapq.merge`. Each part is in order, so a sort of all things gives the same. It reads all of them at once.
async fn merge(args: Args, world: &World) -> Result {
    let mut all = Vec::new();
    for part in &args.items {
        all.extend(world.items(part).await?);
    }
    let sorted = world.look_up("builtins:sorted").await?;
    let args = Args {
        items: vec![all.into_iter().collect()],
        named: args.named,
    };
    let all = world.call(&sorted, "__call__", args).await?;
    world.iterator(&all).await
}

pub(crate) static NAMES: Names = &[
    ("itertools:chain", class!(&[], calling!(chain))),
    ("itertools:chain.from_iterable", calls!(chain_all)),
    (
        "itertools:repeat",
        class!(
            &[],
            quickly!(|args: &Args| {
                let value = args.given(0, "object").cloned().unwrap_or_default();
                Ok(iterator(
                    "itertools:repeat",
                    Repeat {
                        value,
                        left: args.whole(1, "times")?,
                    },
                ))
            })
        ),
    ),
    (
        "itertools:count",
        class!(
            &[],
            quickly!(|args: &Args| {
                let next = args.given(0, "start").cloned().unwrap_or(0.into());
                let step = args.given(1, "step").cloned().unwrap_or(1.into());
                Ok(iterator("itertools:count", Count { next, step }))
            })
        ),
    ),
    ("itertools:islice", class!(&[], calling!(islice))),
    (
        "itertools:compress",
        class!(
            &[],
            calling!(async |args: Args, world: &World| {
                Ok::<_, Error>(iterator(
                    "itertools:compress",
                    Compress {
                        data: Any::of(args.need(0, "data")?, world).await?,
                        selectors: Any::of(args.need(1, "selectors")?, world).await?,
                    },
                ))
            })
        ),
    ),
    (
        "itertools:filterfalse",
        tested!("itertools:filterfalse", Way::Leave),
    ),
    (
        "itertools:takewhile",
        tested!("itertools:takewhile", Way::Until),
    ),
    (
        "itertools:dropwhile",
        tested!("itertools:dropwhile", Way::After),
    ),
    ("itertools:starmap", tested!("itertools:starmap", Way::Star)),
    ("heapq:merge", calls!(merge)),
    (
        "itertools:combinations",
        class!(&[], calling!(combinations)),
    ),
    ("itertools:product", class!(&[], calling!(product))),
    ("itertools:zip_longest", class!(&[], calling!(zip_longest))),
    ("itertools:pairwise", class!(&[], calling!(pairwise))),
    (
        "itertools:batched",
        class!(
            &[],
            calling!(async |args: Args, world: &World| {
                let size = usize::try_from(args.need_whole(1, "n")?)
                    .ok()
                    .filter(|size| *size > 0);
                let size = size.ok_or_else(|| value_error("n must be at least one"))?;
                let all = Any::of(args.need(0, "iterable")?, world).await?;
                Ok::<_, Error>(iterator("itertools:batched", Batched { all, size }))
            })
        ),
    ),
    (
        "itertools:accumulate",
        class!(
            &[],
            calling!(async |args: Args, world: &World| {
                let total = args.named("initial").cloned();
                Ok::<_, Error>(iterator(
                    "itertools:accumulate",
                    Accumulate {
                        all: Any::of(args.need(0, "iterable")?, world).await?,
                        function: args.get(1, "function").cloned(),
                        begins_with_total: total.is_some(),
                        total,
                    },
                ))
            })
        ),
    ),
    (
        "itertools:groupby",
        class!(
            &[],
            calling!(async |args: Args, world: &World| {
                Ok::<_, Error>(iterator(
                    "itertools:groupby",
                    Groups {
                        all: Any::of(args.need(0, "iterable")?, world).await?,
                        key: args.get(1, "key").cloned(),
                        next: None,
                    },
                ))
            })
        ),
    ),
];
