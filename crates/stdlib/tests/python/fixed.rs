//! A clock and new names that are the same in Python and in Rust, see `test-kit/fixed.py`.

use std::sync::Mutex;

use ferrmes_objects::{Args, Error, Names, Native, Result, Val, World};
use futures_util::future::BoxFuture;

type Function = for<'a> fn(Args, &'a World) -> BoxFuture<'a, Result>;

#[derive(Clone, Copy)]
struct Fixed {
    now: Option<f64>,
    step: u32,
    made: u32,
}

static NOW: Mutex<Fixed> = Mutex::new(Fixed {
    now: None,
    step: 0,
    made: 0,
});

pub(crate) fn end() {
    let mut fixed = NOW.lock().unwrap();
    (fixed.now, fixed.step) = (None, 0);
}

fn at(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move {
        let mut fixed = NOW.lock().unwrap();
        let Some(Val::Float(now)) = args.items.first() else {
            return Err(Error::new("builtins:TypeError", "at() needs a time"));
        };
        *fixed = Fixed {
            now: Some(*now),
            step: fixed.step + 1,
            made: 0,
        };
        Ok(Val::None)
    })
}

/// The number of the call of `at` and the next number after it.
fn number() -> (u32, u32) {
    let mut fixed = NOW.lock().unwrap();
    fixed.made += 1;
    (fixed.step, fixed.made)
}

/// The function of the package, for a piece without `at`.
fn real(name: &str) -> Function {
    for (known, native) in ferrmes_stdlib::NAMES.iter().copied().flatten() {
        if let Native::Function(work) = native
            && *known == name
        {
            return *work;
        }
    }
    panic!("{name} is no function")
}

macro_rules! fixed {
    ($name:literal, |$now:ident, $args:ident, $world:ident| $work:expr) => {
        (
            $name,
            Native::Function(|$args, $world| {
                Box::pin(async move {
                    let now = NOW.lock().unwrap().now;
                    match now {
                        Some($now) => $work,
                        None => real($name)($args, $world).await,
                    }
                })
            }),
        )
    };
}

pub(crate) static NAMES: Names = &[
    ("fixed:at", Native::Function(at)),
    fixed!("time:time", |now, _args, _world| Ok(now.into())),
    fixed!("time:time_ns", |now, _args, _world| {
        #[expect(clippy::cast_possible_truncation, reason = "a time of today is small")]
        let millis = (now * 1000.0).round() as i128;
        Ok(Val::Int(millis * 1_000_000))
    }),
    fixed!("datetime:datetime.now", |now, args, world| {
        let zone = args.get(0, "tz").cloned().unwrap_or_default();
        let function = world.name("datetime:datetime.fromtimestamp")?;
        let args = Args::new([now.into(), zone]);
        world.call(&function, "__call__", args).await
    }),
    fixed!("uuid:uuid4", |_now, _args, world| {
        let (step, made) = number();
        let text = format!("{step:08x}000040008000{made:012x}");
        let class = world.name("uuid:UUID")?;
        world
            .call(&class, "__call__", Args::new([text.into()]))
            .await
    }),
    // Hermes makes it with `uuid4`, and the rule in Rust with the crate.
    (
        "session_rules.turns:mint_uid",
        Native::Function(|_, world| {
            Box::pin(async move {
                let make = world.look_up("uuid:uuid4").await?;
                let id = world.call(&make, "__call__", Args::default()).await?;
                world.get(&id, "hex").await
            })
        }),
    ),
    fixed!("secrets:token_hex", |_now, args, _world| {
        let size = args.items.first().and_then(Val::int).unwrap_or(32);
        let size = usize::try_from(size).unwrap_or_default();
        let (step, made) = number();
        let text = format!("{step:08x}{made:08x}").repeat(size);
        Ok(text[..2 * size].into())
    }),
    fixed!("random:uniform", |_now, args, _world| {
        args.need(0, "a").cloned()
    }),
];
