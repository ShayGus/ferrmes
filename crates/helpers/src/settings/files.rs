//! The version of a file: with it, a value that Hermes made from the file stays right until the file changes.

use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use blake2::{Blake2b, Digest, digest::consts::U16};
use serde_json::Value;

use crate::{
    helpers::folders::failed,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, Bytes, Tuple},
    },
    step::Step,
};

/// The time of the last change, the size and the number of the file, and the last change of its facts. A digest of the
/// content comes after them when the clock of the disk is too coarse to show a second change.
pub(crate) type Version = Vec<Value>;

/// Two changes in this time can have the same time on a disk.
const CLOCK: i128 = 2_000_000_000;

macro_rules! files {
    ($name:literal) => {
        concat!("utils.files:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(files!("file_signature"), |call| async {
        let facts = Live::argument(call, "st");
        let names = ["st_mtime_ns", "st_size", "st_ino", "st_ctime_ns"];
        let mut parts = Vec::new();
        for name in names {
            parts.push(facts.field::<Value>(name).await?);
        }
        Ok::<_, HermesError>(Tuple { items: parts })
    }),
    plain!(files!("mtime_is_racy"), &[], |call, mtime_ns: i64| {
        is_new(mtime_ns.into())
    }),
    plain!(files!("content_digest"), &[], |call, data: Bytes| {
        digest(&data.0)
    }),
    plain!(files!("_file_digest"), &[], |call, path: AnyPath| {
        digest_of(&path.0)
    }),
    plain!(files!("racy_content_digest"), &[], |call,
                                                path: AnyPath,
                                                sig: Tuple<
        [i64; 4],
    >| {
        let [changed, _, _, facts] = sig.items;
        if is_new(changed.max(facts).into()) {
            digest_of(&path.0)
        } else {
            String::new()
        }
    }),
    flow!(
        files!("file_cache_version"),
        |call, path: AnyPath, st: Value, always_digest: bool| async move {
            let version = if st.is_null() {
                version(&path.0, always_digest).map_err(|error| failed(&error, &path.0))?
            } else {
                let facts = Live::argument(call, "st");
                let mut parts: [i64; 4] = [0; 4];
                for (part, name) in parts.iter_mut().zip(FACTS) {
                    *part = facts.field(name).await?;
                }
                with_digest(&path.0, parts, always_digest)
            };
            Ok::<_, HermesError>(Tuple { items: version })
        }
    )
    .alone(),
];

const FACTS: [&str; 4] = ["st_mtime_ns", "st_size", "st_ino", "st_ctime_ns"];

/// `st_mtime_ns`, `st_size`, `st_ino` and `st_ctime_ns`.
pub(crate) fn signature(facts: &fs::Metadata) -> [i64; 4] {
    let nanos = |seconds: i64, nanos: i64| seconds.saturating_mul(1_000_000_000) + nanos;
    [
        nanos(facts.mtime(), facts.mtime_nsec()),
        facts.len().cast_signed(),
        facts.ino().cast_signed(),
        nanos(facts.ctime(), facts.ctime_nsec()),
    ]
}

fn is_new(changed: i128) -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    now.as_nanos().cast_signed() - changed < CLOCK
}

fn digest(data: &[u8]) -> String {
    let bytes = Blake2b::<U16>::digest(data);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The digest of the content, or the name of the error in Python.
fn digest_of(path: &Path) -> String {
    match fs::read(path) {
        Ok(data) => digest(&data),
        Err(error) => format!("<{}>", HermesError::os(&error).class_name()),
    }
}

pub(crate) fn with_digest(path: &Path, signature: [i64; 4], always: bool) -> Version {
    let [changed, _, _, facts] = signature;
    let digest = if always || is_new(changed.max(facts).into()) {
        digest_of(path)
    } else {
        String::new()
    };
    let mut version: Version = signature.map(Value::from).into();
    version.push(digest.into());
    version
}

/// The version with its digest. With `always`, the digest does not depend on the age of the file.
pub(crate) fn version(path: &Path, always: bool) -> io::Result<Version> {
    let facts = fs::metadata(path)?;
    Ok(with_digest(path, signature(&facts), always))
}

/// The row of a table that has values by the version of their file. `None` is a value of another version.
pub(crate) async fn of_version<'a>(
    table: &Live<'a>,
    key: &str,
    version: &[Value],
) -> Step<Option<Live<'a>>> {
    let Some(row) = table.make("get", [key]).await? else {
        return Ok(None);
    };
    if row.length().await? < version.len() {
        return Ok(None);
    }
    for (index, part) in version.iter().enumerate() {
        if row.value::<Value>(index).await? != *part {
            return Ok(None);
        }
    }
    Ok(Some(row))
}

/// `table[key] = (*version, *rest)`.
pub(crate) async fn keep(
    table: &Live<'_>,
    key: &str,
    version: &[Value],
    rest: impl IntoIterator<Item = Value>,
) -> Step<()> {
    let items: Vec<Value> = version.iter().cloned().chain(rest).collect();
    table.put("", key, Tuple { items }).await
}
