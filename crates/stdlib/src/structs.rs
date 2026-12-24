//! `struct`: numbers in bytes. The format is a text that Hermes makes while it runs, and the crates for this (`binrw`,
//! `packed_struct` and others) want it when they compile. So the reader of the format is here.

use futures_util::future::BoxFuture;

use crate::{arguments::number_of, prelude::*};

const ERROR: &str = "struct:error";

fn wrong(text: impl Into<Val>) -> Error {
    Error::new(ERROR, text)
}

/// One letter of the format with the number before it.
struct Part {
    code: char,
    count: usize,
    /// The bytes of one value.
    size: usize,
    /// The free bytes before the first value.
    gap: usize,
}

struct Format {
    parts: Vec<Part>,
    is_little: bool,
    size: usize,
}

impl Format {
    fn of(value: &Val) -> Result<Self> {
        let text = text_of(value).or_else(|| String::from_utf8(value.bytes()?.to_vec()).ok());
        let text =
            text.ok_or_else(|| type_error("Struct() argument 1 must be a str or bytes object"))?;
        let rest = text.trim_start_matches(['@', '=', '<', '>', '!']);
        let order = text.chars().next().filter(|_| rest.len() < text.len());
        // Only here the values begin at a multiple of their size.
        let is_native = matches!(order, None | Some('@'));
        let mut format = Self {
            parts: Vec::new(),
            is_little: !matches!(order, Some('>' | '!')),
            size: 0,
        };
        let mut digits = String::new();
        for code in rest.chars().filter(|code| !code.is_whitespace()) {
            if code.is_ascii_digit() {
                digits.push(code);
                continue;
            }
            let size = match code {
                'x' | 'c' | 'b' | 'B' | '?' | 's' => 1,
                'h' | 'H' => 2,
                'l' | 'L' | 'n' | 'N' if is_native => 8,
                'i' | 'I' | 'l' | 'L' | 'f' => 4,
                'q' | 'Q' | 'd' => 8,
                _ => return Err(wrong("bad char in struct format")),
            };
            let count = match std::mem::take(&mut digits).as_str() {
                "" => 1,
                digits => digits
                    .parse()
                    .map_err(|_| wrong("total struct size too long"))?,
            };
            let gap = if is_native {
                format.size.next_multiple_of(size) - format.size
            } else {
                0
            };
            format.size += gap + size * count;
            format.parts.push(Part {
                code,
                count,
                size,
                gap,
            });
        }
        if digits.is_empty() {
            Ok(format)
        } else {
            Err(wrong("repeat count given without format specifier"))
        }
    }

    /// The number of values.
    fn values(&self) -> usize {
        let of = |part: &Part| match part.code {
            'x' => 0,
            's' => 1,
            _ => part.count,
        };
        self.parts.iter().map(of).sum()
    }

    fn pack(&self, values: &[Val]) -> Result<Vec<u8>> {
        if values.len() != self.values() {
            let (all, given) = (self.values(), values.len());
            let text = format!("pack expected {all} items for packing (got {given})");
            return Err(wrong(text));
        }
        let mut values = values.iter();
        let mut bytes = Vec::with_capacity(self.size);
        for part in &self.parts {
            bytes.resize(bytes.len() + part.gap, 0);
            match part.code {
                'x' => bytes.resize(bytes.len() + part.count, 0),
                's' => {
                    let value = values.next().and_then(Val::bytes);
                    let value =
                        value.ok_or_else(|| wrong("argument for 's' must be a bytes object"))?;
                    let end = bytes.len() + part.count;
                    bytes.extend(value.iter().take(part.count));
                    bytes.resize(end, 0);
                }
                _ => {
                    for value in values.by_ref().take(part.count) {
                        let mut one = part.to_bytes(value)?;
                        if !self.is_little {
                            one.reverse();
                        }
                        bytes.extend(one);
                    }
                }
            }
        }
        Ok(bytes)
    }

    fn unpack(&self, bytes: &[u8]) -> Val {
        let mut rest = bytes;
        let mut values = Vec::with_capacity(self.values());
        for part in &self.parts {
            rest = &rest[part.gap..];
            let (own, after) = rest.split_at(part.size * part.count);
            rest = after;
            match part.code {
                'x' => {}
                's' => values.push(own.to_vec().into()),
                _ => values.extend(own.chunks_exact(part.size).map(|one| {
                    let mut one = one.to_vec();
                    if !self.is_little {
                        one.reverse();
                    }
                    part.to_value(&one)
                })),
            }
        }
        Val::tuple(values)
    }
}

impl Part {
    /// The bytes of a value, the smallest part of the number first.
    fn to_bytes(&self, value: &Val) -> Result<Vec<u8>> {
        let code = self.code;
        match code {
            '?' => return Ok(vec![value.is_true().into()]),
            'c' => {
                let value = value.bytes().filter(|bytes| bytes.len() == 1);
                let text = "char format requires a bytes object of length 1";
                return value.map(<[u8]>::to_vec).ok_or_else(|| wrong(text));
            }
            'f' | 'd' => {
                let number =
                    number_of(value).ok_or_else(|| wrong("required argument is not a float"))?;
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "the format asks for a small number"
                )]
                let small = number as f32;
                return Ok(if code == 'f' {
                    small.to_le_bytes().to_vec()
                } else {
                    number.to_le_bytes().to_vec()
                });
            }
            _ => {}
        }
        let number = int_of(value).ok_or_else(|| wrong("required argument is not an integer"))?;
        let all = 1_i128 << (8 * self.size);
        let known = if code.is_ascii_uppercase() {
            0..all
        } else {
            -all / 2..all / 2
        };
        if !known.contains(&number) {
            let (least, most) = (known.start, known.end - 1);
            return Err(wrong(match code {
                'b' => format!("byte format requires ({least}) <= number <= {most}"),
                'B' => format!("ubyte format requires {least} <= number <= {most}"),
                'q' | 'Q' if number < 0 && code == 'Q' => "argument out of range".to_owned(),
                'q' | 'Q' => "int too large to convert".to_owned(),
                _ => format!("'{code}' format requires {least} <= number <= {most}"),
            }));
        }
        Ok(number.to_le_bytes()[..self.size].to_vec())
    }

    fn to_value(&self, bytes: &[u8]) -> Val {
        match (self.code, bytes) {
            ('?', bytes) => (bytes[0] != 0).into(),
            ('c', bytes) => bytes.to_vec().into(),
            ('f', bytes) => {
                f64::from(f32::from_le_bytes(bytes.try_into().unwrap_or_default())).into()
            }
            ('d', bytes) => f64::from_le_bytes(bytes.try_into().unwrap_or_default()).into(),
            (code, bytes) => {
                let number = bytes
                    .iter()
                    .rev()
                    .fold(0, |all, &byte| all << 8 | i128::from(byte));
                let half = 1 << (8 * bytes.len() - 1);
                let is_negative = code.is_ascii_lowercase() && number >= half;
                (if is_negative {
                    number - 2 * half
                } else {
                    number
                })
                .into()
            }
        }
    }
}

fn bytes_of(value: &Val) -> Result<&[u8]> {
    value.bytes().ok_or_else(|| {
        let class = crate::arguments::class_name(value);
        type_error(format!("a bytes-like object is required, not '{class}'"))
    })
}

fn pack(args: &Args) -> Result<Vec<u8>> {
    Format::of(args.need(0, "format")?)?.pack(&args.items[1..])
}

fn unpack(args: &Args) -> Result {
    let format = Format::of(args.need(0, "format")?)?;
    let bytes = bytes_of(args.need(1, "buffer")?)?;
    if bytes.len() == format.size {
        Ok(format.unpack(bytes))
    } else {
        let size = format.size;
        Err(wrong(format!("unpack requires a buffer of {size} bytes")))
    }
}

fn unpack_from(args: &Args) -> Result {
    let format = Format::of(args.need(0, "format")?)?;
    let bytes = bytes_of(args.need(1, "buffer")?)?;
    let offset = args.whole(2, "offset")?.unwrap_or_default();
    let start = usize::try_from(offset).ok();
    let start = start.or_else(|| {
        bytes
            .len()
            .checked_sub(usize::try_from(offset.unsigned_abs()).ok()?)
    });
    let part = start.and_then(|start| bytes.get(start..start.checked_add(format.size)?));
    part.map(|part| format.unpack(part)).ok_or_else(|| {
        let (size, all) = (format.size, bytes.len());
        let least = i128::from(offset).max(0) + i128::try_from(size).unwrap_or_default();
        wrong(format!(
            "unpack_from requires a buffer of at least {least} bytes for unpacking {size} bytes at offset {offset} (actual buffer size is {all})"
        ))
    })
}

/// `struct.Struct(format)`: the functions with one format.
struct OneFormat(Val, usize);

impl Object for OneFormat {
    fn class(&self) -> &'static str {
        "struct:Struct"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "format" => Some(self.0.clone()),
            "size" => Some(self.1.into()),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        ["pack", "unpack", "unpack_from"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        mut args: Args,
        _: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            args.items.insert(0, self.0.clone());
            match name {
                "pack" => pack(&args).map(Val::from),
                "unpack" => unpack(&args),
                "unpack_from" => unpack_from(&args),
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

fn one_format(args: &Args) -> Result {
    let format = args.need(0, "format")?;
    let size = Format::of(format)?.size;
    Ok(Val::object(OneFormat(format.clone(), size)))
}

pub(crate) static NAMES: Names = &[
    ("struct:Struct", class!(&[], quickly!(one_format))),
    (ERROR, Native::Error(&["builtins:Exception"])),
    ("struct:pack", quick!(pack)),
    ("struct:unpack", quick!(unpack)),
    ("struct:unpack_from", quick!(unpack_from)),
    (
        "struct:calcsize",
        quick!(|args: &Args| Ok::<_, Error>(Format::of(args.need(0, "format")?)?.size)),
    ),
];
