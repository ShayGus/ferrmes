//! What Python tells about the computer and its packages: `importlib.metadata`, `pwd`, `grp`, `getpass`, `tomllib` and
//! a few functions of `calendar`, `email.utils` and `locale`.

use std::{fs, os::unix::ffi::OsStrExt, path::PathBuf};

use chrono::{DateTime as Moment, NaiveDate, Offset, TimeDelta};
use ferrmes_objects::{DateTime, Dict, moment::Fixed};
use uzers::os::unix::{GroupExt, UserExt};

use crate::{
    arguments::class_name,
    prelude::*,
    record::{Record, items_of},
    sys,
    types::Fields,
};

const PACKAGE: &str = "importlib.metadata:PathDistribution";
const START: &str = "importlib.metadata:EntryPoint";
const MISSING: &str = "importlib.metadata:PackageNotFoundError";

/// The name of a package as its folder has it.
fn plain(name: &str) -> String {
    let parts = name.split(['-', '_', '.']).filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join("_").to_lowercase()
}

/// The folders `*.dist-info` of the places, with the name of each package.
fn folders(places: Vec<PathBuf>) -> impl Iterator<Item = (String, PathBuf)> {
    let files = places.into_iter().flat_map(|place| {
        let mut files: Vec<_> = fs::read_dir(place)
            .into_iter()
            .flatten()
            .flatten()
            .map(|file| file.path())
            .collect();
        files.sort();
        files
    });
    files.filter_map(|file| {
        let name = file.file_name()?.to_str()?.strip_suffix(".dist-info")?;
        let (name, _) = name.rsplit_once('-')?;
        Some((plain(name), file.clone()))
    })
}

fn places(given: Option<&Val>) -> Result<Vec<PathBuf>> {
    match given.and_then(items_of) {
        Some(places) => places.iter().map(path_of).collect(),
        None => Ok(sys::places()
            .iter()
            .filter_map(|place| path_of(place).ok())
            .collect()),
    }
}

/// The lines `Name: value` at the top of the file `METADATA`.
fn about(folder: &std::path::Path) -> Dict {
    let text = fs::read_to_string(folder.join("METADATA")).unwrap_or_default();
    let lines = text.lines().take_while(|line| !line.is_empty());
    let found = Dict::default();
    for (name, value) in lines.filter_map(|line| line.split_once(": ")) {
        if !name.starts_with(' ') && found.get(name).is_none() {
            found.put(name, value);
        }
    }
    found
}

fn package(folder: &std::path::Path) -> Val {
    let (about, fields) = (about(folder), Dict::default());
    fields.put("version", about.get("Version"));
    fields.put("name", about.get("Name"));
    fields.put("metadata", Val::Dict(Arc::new(about)));
    fields.put("_path", Path::of(folder));
    Val::object(Fields::new(PACKAGE, fields))
}

/// `importlib.metadata.distributions(name=..., path=...)`.
fn distributions(args: &Args) -> Result<Val> {
    let wanted = args.maybe_text(usize::MAX, "name").map(|name| plain(&name));
    let found = folders(places(args.named("path"))?);
    let found = found.filter(|(name, _)| wanted.as_ref().is_none_or(|wanted| wanted == name));
    Ok(found.map(|(_, folder)| package(&folder)).collect())
}

/// `importlib.metadata.version(name)`.
fn version(args: &Args) -> Result<Val> {
    let name = args.text(0, "distribution_name")?;
    let wanted = plain(name);
    let found = folders(places(None)?).find(|(name, _)| *name == wanted);
    let found = found.and_then(|(_, folder)| about(&folder).get("Version"));
    found.ok_or_else(|| Error::with_args(MISSING, vec![name.into()]))
}

/// `importlib.metadata.entry_points()`: the lines `name = value` below `[group]`.
fn entry_points(args: &Args) -> Result<Val> {
    let wanted = args.maybe_text(usize::MAX, "group");
    let mut found = Vec::new();
    for (_, folder) in folders(places(None)?) {
        let Ok(text) = fs::read_to_string(folder.join("entry_points.txt")) else {
            continue;
        };
        let (of, mut group) = (package(&folder), String::new());
        for line in text.lines().map(str::trim) {
            if let Some(name) = line
                .strip_prefix('[')
                .and_then(|line| line.strip_suffix(']'))
            {
                name.clone_into(&mut group);
            } else if let Some((name, value)) = line.split_once('=')
                && wanted.as_ref().is_none_or(|wanted| *wanted == group)
            {
                let fields = Dict::default();
                fields.put("name", name.trim());
                fields.put("value", value.trim());
                fields.put("group", group.as_str());
                fields.put("dist", of.clone());
                found.push(Val::object(Fields::new(START, fields)));
            }
        }
    }
    Ok(found.into_iter().collect())
}

/// `distribution.read_text(filename)`.
fn read_text(args: &Args) -> Result<Option<String>> {
    let place = args.me::<Fields>()?.fields.get("_path").unwrap_or_default();
    let file = path_of(&place)?.join(args.path(1, "filename")?);
    Ok(fs::read_to_string(file).ok())
}

const USER: &[&str] = &[
    "pw_name",
    "pw_passwd",
    "pw_uid",
    "pw_gid",
    "pw_gecos",
    "pw_dir",
    "pw_shell",
];
const GROUP: &[&str] = &["gr_name", "gr_passwd", "gr_gid", "gr_mem"];

fn words(text: &std::ffi::OsStr) -> Val {
    String::from_utf8_lossy(text.as_bytes()).into_owned().into()
}

fn user(user: &uzers::User) -> Val {
    let items = vec![
        words(user.name()),
        words(user.password()),
        user.uid().into(),
        user.primary_group_id().into(),
        words(user.gecos()),
        words(user.home_dir().as_os_str()),
        words(user.shell().as_os_str()),
    ];
    Val::object(Record::new("pwd:struct_passwd", USER, items))
}

fn group(group: &uzers::Group) -> Val {
    let members: Val = group.members().iter().map(|name| words(name)).collect();
    let items = vec![words(group.name()), "x".into(), group.gid().into(), members];
    Val::object(Record::new("grp:struct_group", GROUP, items))
}

fn unknown(text: String) -> Error {
    Error::new("builtins:KeyError", text)
}

fn number(args: &Args, name: &str) -> Result<u32> {
    let number = args.need_whole(0, name)?;
    u32::try_from(number).map_err(|_| unknown(format!("{name} not found: {number}")))
}

/// `getpass.getuser()`.
fn own_name(_: &Args) -> Result<String> {
    let names = ["LOGNAME", "USER", "LNAME", "USERNAME"];
    let known = names.into_iter().filter_map(crate::environ::get);
    let own = || uzers::get_user_by_uid(uzers::get_current_uid());
    known
        .into_iter()
        .find(|name| !name.is_empty())
        .or_else(|| own().map(|user| user.name().to_string_lossy().into_owned()))
        .ok_or_else(|| Error::new("builtins:OSError", "No username set in the environment"))
}

fn from_toml(value: toml::Value) -> Result<Val> {
    Ok(match value {
        toml::Value::String(text) => text.into(),
        toml::Value::Integer(number) => number.into(),
        toml::Value::Float(number) => number.into(),
        toml::Value::Boolean(value) => value.into(),
        toml::Value::Datetime(time) => {
            return Err(Error::new(
                "builtins:NotImplementedError",
                format!("the gateway does not read the time {time} of a TOML file"),
            ));
        }
        toml::Value::Array(items) => {
            let items = items.into_iter().map(from_toml);
            items.collect::<Result<_>>()?
        }
        toml::Value::Table(items) => {
            let found = Dict::default();
            for (name, value) in items {
                found.put(name.as_str(), from_toml(value)?);
            }
            Val::Dict(Arc::new(found))
        }
    })
}

/// `tomllib.loads(text)`.
fn toml_of(args: &Args) -> Result<Val> {
    let wrong =
        |error: &dyn std::fmt::Display| Error::new("tomllib:TOMLDecodeError", error.to_string());
    let text: toml::Table = args
        .text(0, "s")?
        .parse()
        .map_err(|error: toml::de::Error| wrong(&error.message()))?;
    from_toml(toml::Value::Table(text))
}

/// `calendar.timegm(tuple)`.
fn timegm(args: &Args) -> Result<i64> {
    let parts = items_of(args.need(0, "tuple")?).unwrap_or_default();
    let mut parts = parts.iter().map(|part| part.int().unwrap_or_default());
    let mut next = || i64::try_from(parts.next().unwrap_or_default()).unwrap_or_default();
    let (year, month, day) = (next(), next(), next());
    let (hours, minutes, seconds) = (next(), next(), next());
    let first = i32::try_from(year).ok().zip(u32::try_from(month).ok());
    let first = first.and_then(|(year, month)| NaiveDate::from_ymd_opt(year, month, 1));
    let first = first.ok_or_else(|| value_error("month must be in 1..12"))?;
    let days = first.signed_duration_since(NaiveDate::default()).num_days() + day - 1;
    Ok(((days * 24 + hours) * 60 + minutes) * 60 + seconds)
}

/// `email.utils.parsedate_to_datetime(data)`.
fn date_of_mail(args: &Args) -> Result<Val> {
    let value = args.need(0, "data")?;
    let text = text_of(value)
        .ok_or_else(|| type_error(format!("'{}' object is not a date", class_name(value))))?;
    let time = Moment::parse_from_rfc2822(text.trim());
    let time = time.map_err(|_| value_error(format!("Invalid date value or format \"{text}\"")))?;
    // Python has no zone for `-0000`, and UTC for `GMT` and `+0000`.
    let has_zone = !text.trim_end().ends_with("-0000");
    let offset = TimeDelta::seconds(time.offset().fix().local_minus_utc().into());
    let zone = has_zone.then(|| Fixed::of(offset));
    Ok(Val::object(DateTime::new(time.naive_local(), zone)))
}

pub(crate) static NAMES: Names = &[
    ("importlib.metadata:version", slow!(version)),
    ("importlib.metadata:distributions", slow!(distributions)),
    ("importlib.metadata:entry_points", slow!(entry_points)),
    (
        "importlib.metadata:PathDistribution.read_text",
        slow!(read_text),
    ),
    (MISSING, Native::Error(&["builtins:ModuleNotFoundError"])),
    ("importlib:invalidate_caches", quick!(|_: &Args| Ok(()))),
    ("tomllib:loads", quick!(toml_of)),
    (
        "tomllib:TOMLDecodeError",
        Native::Error(&["builtins:ValueError"]),
    ),
    ("calendar:timegm", quick!(timegm)),
    ("email.utils:parsedate_to_datetime", quick!(date_of_mail)),
    ("getpass:getuser", quick!(own_name)),
    (
        "locale:getpreferredencoding",
        quick!(|_: &Args| Ok("UTF-8")),
    ),
    (
        "codecs:BOM_UTF16_LE",
        value!(Val::Bytes(b"\xff\xfe".to_vec().into())),
    ),
    (
        "codecs:BOM_UTF16_BE",
        value!(Val::Bytes(b"\xfe\xff".to_vec().into())),
    ),
    (
        "pwd:getpwuid",
        quick!(|args: &Args| {
            let number = number(args, "uid")?;
            let found = uzers::get_user_by_uid(number);
            found
                .map(|found| user(&found))
                .ok_or_else(|| unknown(format!("getpwuid(): uid not found: {number}")))
        }),
    ),
    (
        "pwd:getpwnam",
        quick!(|args: &Args| {
            let name = args.text(0, "name")?;
            let found = uzers::get_user_by_name(name);
            found
                .map(|found| user(&found))
                .ok_or_else(|| unknown(format!("getpwnam(): name not found: '{name}'")))
        }),
    ),
    (
        "grp:getgrgid",
        quick!(|args: &Args| {
            let number = number(args, "id")?;
            let found = uzers::get_group_by_gid(number);
            found
                .map(|found| group(&found))
                .ok_or_else(|| unknown(format!("getgrgid(): gid not found: {number}")))
        }),
    ),
    (
        "grp:getgrnam",
        quick!(|args: &Args| {
            let name = args.text(0, "name")?;
            let found = uzers::get_group_by_name(name);
            found
                .map(|found| group(&found))
                .ok_or_else(|| unknown(format!("getgrnam(): name not found: '{name}'")))
        }),
    ),
];
