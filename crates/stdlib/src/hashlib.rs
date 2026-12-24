//! `hashlib` and `hmac`.

use blake2::{
    Blake2b,
    digest::consts::{U8, U10, U12, U16, U20, U32, U64},
};
use futures_util::future::BoxFuture;
use hmac::{KeyInit, Mac, SimpleHmac};
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha224, Sha256, Sha384, Sha512, digest::block_api::BlockSizeUser};
use subtle::ConstantTimeEq as _;

use crate::{arguments::class_name, prelude::*};

/// A sum that gets its bytes in parts.
trait Sum: Send {
    fn add(&mut self, bytes: &[u8]);
    fn done(&self) -> Vec<u8>;
    fn copy(&self) -> Box<dyn Sum>;
}

#[derive(Clone)]
struct Plain<D>(D);

impl<D: Digest + Clone + Send + 'static> Sum for Plain<D> {
    fn add(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    fn done(&self) -> Vec<u8> {
        self.0.clone().finalize().to_vec()
    }

    fn copy(&self) -> Box<dyn Sum> {
        Box::new(self.clone())
    }
}

/// `hashlib.blake2b(data, digest_size=64)`.
fn blake2b(args: &Args) -> Result {
    let size = args.whole(1, "digest_size")?.unwrap_or(64);
    let mut sum: Box<dyn Sum> = match size {
        8 => Box::new(Plain(Blake2b::<U8>::new())),
        10 => Box::new(Plain(Blake2b::<U10>::new())),
        12 => Box::new(Plain(Blake2b::<U12>::new())),
        16 => Box::new(Plain(Blake2b::<U16>::new())),
        20 => Box::new(Plain(Blake2b::<U20>::new())),
        32 => Box::new(Plain(Blake2b::<U32>::new())),
        64 => Box::new(Plain(Blake2b::<U64>::new())),
        // The crate needs each size when it is compiled. Hermes uses no other one.
        _ => {
            return Err(value_error(format!(
                "blake2b has no digest_size {size} here"
            )));
        }
    };
    if let Some(first) = args.given(0, "data") {
        sum.add(bytes(first)?);
    }
    Ok(Val::object(Hash {
        class: "_blake2:blake2b",
        name: "blake2b".to_owned(),
        size: usize::try_from(size).unwrap_or_default(),
        block: 128,
        sum: Mutex::new(sum),
    }))
}

/// The same with a key.
#[derive(Clone)]
struct Keyed<M>(M);

impl<M: Mac + Clone + Send + 'static> Sum for Keyed<M> {
    fn add(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    fn done(&self) -> Vec<u8> {
        self.0.clone().finalize().into_bytes().to_vec()
    }

    fn copy(&self) -> Box<dyn Sum> {
        Box::new(self.clone())
    }
}

/// What a new sum is made of.
struct Kind {
    name: &'static str,
    size: usize,
    block: usize,
    sum: Box<dyn Sum>,
}

fn kind<D>(name: &'static str, key: Option<&[u8]>) -> Result<Kind>
where
    D: Digest + BlockSizeUser + Clone + Send + 'static,
    SimpleHmac<D>: Clone,
{
    let sum: Box<dyn Sum> = match key {
        None => Box::new(Plain(D::new())),
        Some(key) => {
            let sum = <SimpleHmac<D> as KeyInit>::new_from_slice(key);
            Box::new(Keyed(sum.map_err(|error| value_error(error.to_string()))?))
        }
    };
    Ok(Kind {
        name,
        size: <D as Digest>::output_size(),
        block: D::block_size(),
        sum,
    })
}

fn kind_of(name: &str, key: Option<&[u8]>) -> Result<Kind> {
    match name.to_ascii_lowercase().replace('-', "").as_str() {
        "md5" => kind::<Md5>("md5", key),
        "sha1" => kind::<Sha1>("sha1", key),
        "sha224" => kind::<Sha224>("sha224", key),
        "sha256" => kind::<Sha256>("sha256", key),
        "sha384" => kind::<Sha384>("sha384", key),
        "sha512" => kind::<Sha512>("sha512", key),
        _ => Err(value_error(format!("unsupported hash type {name}"))),
    }
}

struct Hash {
    class: &'static str,
    name: String,
    size: usize,
    block: usize,
    sum: Mutex<Box<dyn Sum>>,
}

impl Hash {
    fn new(name: &str, key: Option<&[u8]>, first: Option<&Val>) -> Result<Self> {
        let mut kind = kind_of(name, key)?;
        if let Some(first) = first.filter(|first| !first.is_none()) {
            kind.sum.add(bytes(first)?);
        }
        let (class, before) = match key {
            None => ("_hashlib:HASH", ""),
            Some(_) => ("hmac:HMAC", "hmac-"),
        };
        Ok(Self {
            class,
            name: format!("{before}{}", kind.name),
            size: kind.size,
            block: kind.block,
            sum: Mutex::new(kind.sum),
        })
    }
}

fn bytes(value: &Val) -> Result<&[u8]> {
    value.bytes().ok_or_else(|| {
        type_error(match value {
            Val::Text(_) => "Strings must be encoded before hashing",
            _ => "object supporting the buffer API required",
        })
    })
}

impl Object for Hash {
    fn class(&self) -> &str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "name" => Some(self.name.as_str().into()),
            "digest_size" => Some(self.size.into()),
            "block_size" => Some(self.block.into()),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        ["update", "digest", "hexdigest", "copy"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "update" => {
                    lock(&self.sum).add(bytes(args.need(0, "data")?)?);
                    Val::None
                }
                "digest" => lock(&self.sum).done().into(),
                "hexdigest" => base16ct::lower::encode_string(&lock(&self.sum).done()).into(),
                "copy" => Val::object(Self {
                    class: self.class,
                    name: self.name.clone(),
                    size: self.size,
                    block: self.block,
                    sum: Mutex::new(lock(&self.sum).copy()),
                }),
                _ => return Err(Error::no_field(self.class, name)),
            })
        })
    }
}

/// The name of a sum: a text, or a function such as `hashlib.sha256`.
fn name_of(value: &Val, world: &World) -> Result<String> {
    if let Some(name) = text_of(value) {
        return Ok(name);
    }
    let name = world.name_of(value);
    let name = name.and_then(|name| Some(name.strip_prefix("hashlib:")?.to_owned()));
    name.ok_or_else(|| value_error("Unsupported digestmod"))
}

/// `hashlib.file_digest(file, digest)`.
async fn of_file(args: Args, world: &World) -> Result {
    let hash = Hash::new(&name_of(args.need(1, "digest")?, world)?, None, None)?;
    let file = args.need(0, "fileobj")?;
    loop {
        let part = world
            .call(file, "read", Args::new([(1 << 18).into()]))
            .await?;
        let part = bytes(&part)?;
        if part.is_empty() {
            return Ok(Val::object(hash));
        }
        lock(&hash.sum).add(part);
    }
}

/// `hmac.new(key, msg, digestmod)`.
fn keyed(args: &Args, world: &World) -> Result<Hash> {
    let key = args.need(0, "key")?;
    let key = key.bytes().ok_or_else(|| {
        let class = class_name(key);
        type_error(format!(
            "key: expected bytes or bytearray, but got '{class}'"
        ))
    })?;
    let kind = args
        .given(2, "digestmod")
        .ok_or_else(|| type_error("Missing required argument 'digestmod'."))?;
    Hash::new(&name_of(kind, world)?, Some(key), args.given(1, "msg"))
}

/// `hmac.compare_digest(a, b)`: the time does not tell where the difference is.
fn compare(args: &Args) -> Result<bool> {
    let (a, b) = (args.need(0, "a")?, args.need(1, "b")?);
    Ok(match (a, b) {
        (Val::Text(a), Val::Text(b)) if a.is_ascii() && b.is_ascii() => {
            a.as_bytes().ct_eq(b.as_bytes()).into()
        }
        (Val::Text(_), Val::Text(_)) => {
            let text = "comparing strings with non-ASCII characters is not supported";
            return Err(type_error(text));
        }
        (Val::Bytes(a), Val::Bytes(b)) => a.ct_eq(b).into(),
        (Val::Bytes(_), other) | (other, Val::Bytes(_)) => {
            let class = class_name(other);
            return Err(type_error(format!(
                "a bytes-like object is required, not '{class}'"
            )));
        }
        _ => {
            let (a, b) = (class_name(a), class_name(b));
            return Err(type_error(format!(
                "unsupported operand types(s) or combination of types: '{a}' and '{b}'"
            )));
        }
    })
}

macro_rules! sums {
    ($($name:literal),*) => {
        pub(crate) static NAMES: Names = &[
            $((
                concat!("hashlib:", $name),
                quick!(|args: &Args| Ok::<_, Error>(Val::object(Hash::new($name, None, args.given(0, "data"))?))),
            ),)*
            ("_hashlib:openssl_sha1", Native::Same("hashlib:sha1")),
            (
                "hashlib:new",
                quick!(|args: &Args| {
                    let hash = Hash::new(args.text(0, "name")?, None, args.given(1, "data"))?;
                    Ok::<_, Error>(Val::object(hash))
                }),
            ),
            ("hashlib:file_digest", calls!(of_file)),
            ("hashlib:blake2b", quick!(blake2b)),
            (
                "hmac:new",
                calls!(async |args: Args, world: &World| Ok::<_, Error>(Val::object(keyed(&args, world)?))),
            ),
            (
                "hmac:digest",
                calls!(async |args: Args, world: &World| {
                    let hash = keyed(&args, world)?;
                    let sum = lock(&hash.sum).done();
                    Ok::<_, Error>(sum)
                }),
            ),
            ("hmac:compare_digest", quick!(compare)),
            ("secrets:compare_digest", quick!(compare)),
        ];
    };
}

sums!("md5", "sha1", "sha224", "sha256", "sha384", "sha512");
