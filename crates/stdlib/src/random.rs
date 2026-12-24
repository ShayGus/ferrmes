//! `random`, `secrets` and `uuid`. All of them take their numbers from the system.

use rand::seq::{IndexedRandom as _, SliceRandom as _};
use uuid::Uuid;

use crate::{any::Generic, os, prelude::*};

/// The place of the first argument: a method of `random.Random` has its object before it.
fn shift(args: &Args) -> usize {
    usize::from(
        args.items
            .first()
            .is_some_and(|own| own.as_object::<Source>().is_some()),
    )
}

fn uniform(args: &Args) -> Result<f64> {
    let first = shift(args);
    let (a, b) = (
        args.need_float(first, "a")?,
        args.need_float(first + 1, "b")?,
    );
    Ok(a + (b - a) * rand::random::<f64>())
}

fn randint(args: &Args) -> Result<i64> {
    let first = shift(args);
    let (a, b) = (
        args.need_whole(first, "a")?,
        args.need_whole(first + 1, "b")?,
    );
    if b < a {
        return Err(value_error(format!("empty range in randint({a}, {b})")));
    }
    Ok(rand::random_range(a..=b))
}

fn randrange(args: &Args) -> Result<i64> {
    let first = shift(args);
    let start = args.need_whole(first, "start")?;
    let (start, end) = match args.whole(first + 1, "stop")? {
        Some(end) => (start, end),
        None => (0, start),
    };
    let step = args.whole(first + 2, "step")?.unwrap_or(1);
    if step == 0 {
        return Err(value_error("zero step for randrange()"));
    }
    let count = (end - start + step - step.signum()) / step;
    if count <= 0 {
        let text = if args.items.len() > first + 2 {
            format!("empty range in randrange({start}, {end}, {step})")
        } else if args.items.len() > first + 1 {
            format!("empty range in randrange({start}, {end})")
        } else {
            "empty range for randrange()".to_owned()
        };
        return Err(value_error(text));
    }
    Ok(start + step * rand::random_range(0..count))
}

async fn choice(args: Args, world: &World) -> Result {
    let items = world.items(args.need(shift(&args), "seq")?).await?;
    items.choose(&mut rand::rng()).cloned().ok_or_else(|| {
        Error::new(
            "builtins:IndexError",
            "Cannot choose from an empty sequence",
        )
    })
}

fn shuffle(args: &Args) -> Result<()> {
    if let Val::List(list) = args.need(shift(args), "x")? {
        list.items().shuffle(&mut rand::rng());
    }
    Ok(())
}

async fn sample(args: Args, world: &World) -> Result {
    let first = shift(&args);
    let mut items = world.items(args.need(first, "population")?).await?;
    let count = usize::try_from(args.need_whole(first + 1, "k")?).unwrap_or(usize::MAX);
    if count > items.len() {
        return Err(value_error("Sample larger than population or is negative"));
    }
    items.shuffle(&mut rand::rng());
    Ok(items.into_iter().take(count).collect())
}

fn random_bits(args: &Args) -> Result<i128> {
    let count = args.need_whole(shift(args), "k")?;
    if count < 0 {
        return Err(value_error("number of bits must be non-negative"));
    }
    // The store has no larger numbers.
    let count = u32::try_from(count).unwrap_or(u32::MAX).min(126);
    Ok(rand::random_range(0..1_i128 << count))
}

/// `random.Random()`. Its numbers never repeat, also not after `seed`.
struct Source;

impl Object for Source {
    fn class(&self) -> &'static str {
        "random:Random"
    }
}

/// The bytes that `secrets` takes when nobody says how many.
fn token(args: &Args) -> Result<Vec<u8>> {
    let count = args.whole(0, "nbytes")?.unwrap_or(32);
    let count = usize::try_from(count).map_err(|_| value_error("negative argument not allowed"))?;
    os::random_bytes(count)
}

fn hex(bytes: &[u8]) -> String {
    base16ct::lower::encode_string(bytes)
}

/// `uuid.UUID`.
pub(crate) struct Id(pub Uuid);

impl Object for Id {
    fn class(&self) -> &'static str {
        "uuid:UUID"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "hex" => self.0.simple().to_string().into(),
            "bytes" => self.0.as_bytes().to_vec().into(),
            "int" => i128::try_from(self.0.as_u128()).ok()?.into(),
            // Other kinds of numbers have no version.
            "version" => (self.0.get_variant() == uuid::Variant::RFC4122)
                .then(|| self.0.get_version_num())
                .into(),
            "urn" => self.0.urn().to_string().into(),
            _ => return None,
        })
    }

    fn text(&self) -> Option<String> {
        Some(self.0.hyphenated().to_string())
    }

    fn repr(&self) -> Option<String> {
        Some(format!("UUID('{}')", self.0.hyphenated()))
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple([
            "uuid:UUID".into(),
            self.0.as_bytes().to_vec().into(),
        ]))
    }
}

fn read_id(args: &Args) -> Result<Val> {
    if let Some(bytes) = args.given(1, "bytes").and_then(Val::bytes) {
        let id = Uuid::from_slice(bytes);
        let id = id.map_err(|_| value_error("bytes is not a 16-char string"))?;
        return Ok(Val::object(Id(id)));
    }
    let text = args.maybe_text(0, "hex").ok_or_else(|| {
        type_error("one of the hex, bytes, bytes_le, fields, or int arguments must be given")
    })?;
    // Python takes away these parts wherever they are.
    let digits = text.replace("urn:", "").replace("uuid:", "");
    let digits = digits.trim_matches(['{', '}']).replace('-', "");
    if digits.chars().count() != 32 {
        return Err(value_error("badly formed hexadecimal UUID string"));
    }
    let number = u128::from_str_radix(&digits, 16).map_err(|_| {
        let digits = Val::from(digits.as_str()).repr();
        value_error(format!("invalid literal for int() with base 16: {digits}"))
    })?;
    Ok(Val::object(Id(Uuid::from_u128(number))))
}

fn uuid5(args: &Args) -> Result<Val> {
    let space: Arc<Id> = args.me()?;
    let name = args.need(1, "name")?;
    let bytes = match name {
        Val::Bytes(bytes) => bytes.to_vec(),
        name => name.to_text().into_bytes(),
    };
    Ok(Val::object(Id(Uuid::new_v5(&space.0, &bytes))))
}

pub(crate) static NAMES: Names = &[
    (
        "random:random",
        quick!(|_: &Args| Ok(rand::random::<f64>())),
    ),
    ("random:uniform", quick!(uniform)),
    ("random:randint", quick!(randint)),
    ("random:randrange", quick!(randrange)),
    ("random:choice", calls!(choice)),
    ("random:shuffle", quick!(shuffle)),
    ("random:sample", calls!(sample)),
    ("random:getrandbits", quick!(random_bits)),
    ("random:seed", quick!(|_: &Args| Ok(()))),
    (
        "random:Random",
        class!(&[], quickly!(|_: &Args| Ok(Val::object(Source)))),
    ),
    (
        "random:SystemRandom",
        class!(
            &["random:Random"],
            quickly!(|_: &Args| Ok(Val::object(Source)))
        ),
    ),
    (
        "random:Random.random",
        quick!(|_: &Args| Ok(rand::random::<f64>())),
    ),
    ("random:Random.uniform", quick!(uniform)),
    ("random:Random.randint", quick!(randint)),
    ("random:Random.randrange", quick!(randrange)),
    ("random:Random.choice", calls!(choice)),
    ("random:Random.shuffle", quick!(shuffle)),
    ("random:Random.sample", calls!(sample)),
    ("random:Random.getrandbits", quick!(random_bits)),
    ("random:Random.seed", quick!(|_: &Args| Ok(()))),
    ("secrets:token_bytes", quick!(token)),
    (
        "secrets:token_hex",
        quick!(|args: &Args| Ok(hex(&token(args)?))),
    ),
    (
        "secrets:token_urlsafe",
        quick!(|args: &Args| {
            use base64::Engine as _;
            Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(token(args)?))
        }),
    ),
    ("secrets:randbits", quick!(random_bits)),
    (
        "secrets:randbelow",
        quick!(|args: &Args| {
            let end = usize::try_from(args.need_whole(0, "exclusive_upper_bound")?);
            let end = end.ok().filter(|end| *end > 0);
            let end = end.ok_or_else(|| value_error("Upper bound must be positive."))?;
            Ok(rand::random_range(0..end))
        }),
    ),
    ("secrets:choice", calls!(choice)),
    ("uuid:UUID", class!(&[], quickly!(read_id))),
    (
        "uuid:uuid4",
        quick!(|_: &Args| Ok(Val::object(Id(Uuid::new_v4())))),
    ),
    ("uuid:uuid5", quick!(uuid5)),
    (
        "uuid:NAMESPACE_URL",
        value!(Val::object(Id(Uuid::NAMESPACE_URL))),
    ),
    (
        "uuid:NAMESPACE_DNS",
        value!(Val::object(Id(Uuid::NAMESPACE_DNS))),
    ),
    (
        "uuid:NAMESPACE_OID",
        value!(Val::object(Id(Uuid::NAMESPACE_OID))),
    ),
];
